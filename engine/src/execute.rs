//! The 8086 instruction interpreter.
//!
//! Execution consumes the assembled instruction IR directly; it does not
//! generate or decode machine-code bytes. Supported instructions cover the
//! arithmetic, logic, data-movement and control-flow subset in the README.
//! Instructions that the assembler accepts but the interpreter does not yet
//! model produce an explicit [`RuntimeFault::UnsupportedInstruction`] fault
//! rather than being silently skipped.

use crate::cpu::{Cpu, CpuStatus};
use crate::faults::RuntimeFault;
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, Mnemonic, Register, ResolvedOperand, Size};

impl Cpu {
    pub(crate) fn execute(
        &mut self,
        instruction: &AssembledInstruction,
    ) -> Result<(), RuntimeFault> {
        let address = instruction.address;
        let mnemonic = instruction.mnemonic;

        match mnemonic {
            Mnemonic::Nop => {
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Hlt => {
                self.advance(instruction.size);
                self.status = CpuStatus::Halted;
                Ok(())
            }
            Mnemonic::Mov => self.execute_mov(instruction),
            Mnemonic::Add
            | Mnemonic::Adc
            | Mnemonic::Sub
            | Mnemonic::Sbb
            | Mnemonic::Cmp
            | Mnemonic::And
            | Mnemonic::Or
            | Mnemonic::Xor => self.execute_binary(instruction),
            Mnemonic::Inc | Mnemonic::Dec => self.execute_inc_dec(instruction),
            Mnemonic::Neg | Mnemonic::Not => self.execute_unary(instruction),
            Mnemonic::Jmp => self.execute_jmp(instruction),
            Mnemonic::Je
            | Mnemonic::Jne
            | Mnemonic::Ja
            | Mnemonic::Jbe
            | Mnemonic::Jc
            | Mnemonic::Jnc
            | Mnemonic::Jg
            | Mnemonic::Jge
            | Mnemonic::Jl
            | Mnemonic::Jle
            | Mnemonic::Jp
            | Mnemonic::Jnp
            | Mnemonic::Jo
            | Mnemonic::Jno
            | Mnemonic::Js
            | Mnemonic::Jns => self.execute_conditional_jump(instruction),
            Mnemonic::Jcxz => {
                if self.registers.cx == 0 {
                    self.jump_to_target(instruction)?;
                } else {
                    self.advance(instruction.size);
                }
                Ok(())
            }
            Mnemonic::Loop | Mnemonic::Loope | Mnemonic::Loopne => self.execute_loop(instruction),
            _ => Err(RuntimeFault::UnsupportedInstruction {
                mnemonic,
                address,
                location: None,
            }),
        }
    }

    fn execute_mov(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let address = instruction.address;
        let destination = instruction.operands.first().ok_or_else(|| {
            RuntimeFault::invalid_operand(address, "MOV is missing its destination")
        })?;
        let source = instruction
            .operands
            .get(1)
            .ok_or_else(|| RuntimeFault::invalid_operand(address, "MOV is missing its source"))?;

        if let ResolvedOperand::Register(Register::Cs) = destination {
            return Err(RuntimeFault::InvalidRegisterWrite {
                register: Register::Cs,
                location: None,
            });
        }
        if destination.size() != source.size() {
            return Err(RuntimeFault::invalid_operand(
                address,
                "MOV operands have different widths",
            ));
        }
        let value = self.read_operand(source, address)?;
        self.write_operand(destination, value, address)?;
        self.advance(instruction.size);
        Ok(())
    }

    fn execute_binary(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let address = instruction.address;
        let destination = instruction.operands.first().ok_or_else(|| {
            RuntimeFault::invalid_operand(address, "binary operation is missing its destination")
        })?;
        let source = instruction.operands.get(1).ok_or_else(|| {
            RuntimeFault::invalid_operand(address, "binary operation is missing its source")
        })?;
        let width = destination.size();
        if width != source.size() {
            return Err(RuntimeFault::invalid_operand(
                address,
                "binary operands have different widths",
            ));
        }

        let lhs = self.read_operand(destination, address)?;
        let rhs = self.read_operand(source, address)?;
        let mnemonic = instruction.mnemonic;

        match mnemonic {
            Mnemonic::Add => {
                self.flags.set_add(lhs, rhs, false, width);
                self.write_operand(destination, lhs.wrapping_add(rhs), address)?;
            }
            Mnemonic::Adc => {
                let carry = self.flags.carry;
                self.flags.set_add(lhs, rhs, carry, width);
                let result = lhs.wrapping_add(rhs).wrapping_add(u16::from(carry));
                self.write_operand(destination, result, address)?;
            }
            Mnemonic::Sub | Mnemonic::Cmp => {
                self.flags.set_sub(lhs, rhs, false, width);
                if mnemonic == Mnemonic::Sub {
                    self.write_operand(destination, lhs.wrapping_sub(rhs), address)?;
                }
            }
            Mnemonic::Sbb => {
                let borrow = self.flags.carry;
                self.flags.set_sub(lhs, rhs, borrow, width);
                let result = lhs.wrapping_sub(rhs).wrapping_sub(u16::from(borrow));
                self.write_operand(destination, result, address)?;
            }
            Mnemonic::And => {
                let result = lhs & rhs;
                self.flags.set_logic(result, width);
                self.write_operand(destination, result, address)?;
            }
            Mnemonic::Or => {
                let result = lhs | rhs;
                self.flags.set_logic(result, width);
                self.write_operand(destination, result, address)?;
            }
            Mnemonic::Xor => {
                let result = lhs ^ rhs;
                self.flags.set_logic(result, width);
                self.write_operand(destination, result, address)?;
            }
            _ => {
                return Err(RuntimeFault::UnsupportedInstruction {
                    mnemonic,
                    address,
                    location: None,
                })
            }
        }

        self.advance(instruction.size);
        Ok(())
    }

    fn execute_inc_dec(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let address = instruction.address;
        let operand = instruction.operands.first().ok_or_else(|| {
            RuntimeFault::invalid_operand(address, "INC/DEC is missing its operand")
        })?;
        let width = operand.size();
        let value = self.read_operand(operand, address)?;
        let (result, incremental) = match instruction.mnemonic {
            Mnemonic::Inc => (value.wrapping_add(1), true),
            Mnemonic::Dec => (value.wrapping_sub(1), false),
            _ => {
                return Err(RuntimeFault::UnsupportedInstruction {
                    mnemonic: instruction.mnemonic,
                    address,
                    location: None,
                })
            }
        };
        if incremental {
            self.flags.set_increment(value, width);
        } else {
            self.flags.set_decrement(value, width);
        }
        self.write_operand(operand, result, address)?;
        self.advance(instruction.size);
        Ok(())
    }

    fn execute_unary(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let address = instruction.address;
        let operand = instruction.operands.first().ok_or_else(|| {
            RuntimeFault::invalid_operand(address, "unary operation is missing its operand")
        })?;
        let width = operand.size();
        let value = self.read_operand(operand, address)?;
        match instruction.mnemonic {
            Mnemonic::Neg => {
                self.flags.set_neg(value, width);
                self.write_operand(operand, 0u16.wrapping_sub(value), address)?;
            }
            Mnemonic::Not => {
                // NOT is the one logical operation that does not touch flags.
                self.write_operand(operand, !value, address)?;
            }
            mnemonic => {
                return Err(RuntimeFault::UnsupportedInstruction {
                    mnemonic,
                    address,
                    location: None,
                })
            }
        }
        self.advance(instruction.size);
        Ok(())
    }

    fn execute_jmp(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        match instruction.operands.first() {
            Some(ResolvedOperand::Immediate { value, .. }) => {
                self.ip = *value as u16;
                Ok(())
            }
            _ => Err(RuntimeFault::UnsupportedInstruction {
                mnemonic: Mnemonic::Jmp,
                address: instruction.address,
                location: None,
            }),
        }
    }

    fn execute_conditional_jump(
        &mut self,
        instruction: &AssembledInstruction,
    ) -> Result<(), RuntimeFault> {
        if self.condition_met(instruction.mnemonic) {
            self.jump_to_target(instruction)?;
        } else {
            self.advance(instruction.size);
        }
        Ok(())
    }

    fn condition_met(&self, mnemonic: Mnemonic) -> bool {
        let flags = self.flags;
        match mnemonic {
            Mnemonic::Je => flags.zero,
            Mnemonic::Jne => !flags.zero,
            Mnemonic::Ja => !flags.carry && !flags.zero,
            Mnemonic::Jbe => flags.carry || flags.zero,
            Mnemonic::Jc => flags.carry,
            Mnemonic::Jnc => !flags.carry,
            Mnemonic::Jg => !flags.zero && flags.sign == flags.overflow,
            Mnemonic::Jge => flags.sign == flags.overflow,
            Mnemonic::Jl => flags.sign != flags.overflow,
            Mnemonic::Jle => flags.zero || flags.sign != flags.overflow,
            Mnemonic::Jp => flags.parity,
            Mnemonic::Jnp => !flags.parity,
            Mnemonic::Jo => flags.overflow,
            Mnemonic::Jno => !flags.overflow,
            Mnemonic::Js => flags.sign,
            Mnemonic::Jns => !flags.sign,
            _ => false,
        }
    }

    fn execute_loop(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let counter = self.registers.cx.wrapping_sub(1);
        self.registers.write(Register::Cx, counter);
        let take = match instruction.mnemonic {
            Mnemonic::Loop => counter != 0,
            Mnemonic::Loope => counter != 0 && self.flags.zero,
            Mnemonic::Loopne => counter != 0 && !self.flags.zero,
            _ => false,
        };
        if take {
            self.jump_to_target(instruction)?;
        } else {
            self.advance(instruction.size);
        }
        Ok(())
    }

    fn jump_to_target(&mut self, instruction: &AssembledInstruction) -> Result<(), RuntimeFault> {
        match instruction.operands.first() {
            Some(ResolvedOperand::Immediate { value, .. }) => {
                self.ip = *value as u16;
                Ok(())
            }
            _ => Err(RuntimeFault::invalid_operand(
                instruction.address,
                "jump target is not an immediate address",
            )),
        }
    }

    pub(crate) fn advance(&mut self, size: u32) {
        self.ip = self.ip.wrapping_add(size as u16);
    }

    fn read_operand(&self, operand: &ResolvedOperand, address: u16) -> Result<u16, RuntimeFault> {
        match operand {
            ResolvedOperand::Register(register) => Ok(self.registers.read(*register)),
            ResolvedOperand::Immediate { value, size, .. } => {
                let mask = Flags::width_mask(*size) as i64;
                Ok((*value & mask) as u16)
            }
            ResolvedOperand::Memory { size, .. } => {
                let (segment, offset) = self.memory_location(operand, address)?;
                Ok(match size {
                    Size::Byte => u16::from(self.memory.read_byte(segment, offset)),
                    Size::Word => self.memory.read_word(segment, offset),
                })
            }
        }
    }

    fn write_operand(
        &mut self,
        operand: &ResolvedOperand,
        value: u16,
        address: u16,
    ) -> Result<(), RuntimeFault> {
        match operand {
            ResolvedOperand::Register(register) => {
                if *register == Register::Cs {
                    return Err(RuntimeFault::InvalidRegisterWrite {
                        register: Register::Cs,
                        location: None,
                    });
                }
                self.registers.write(*register, value);
                Ok(())
            }
            ResolvedOperand::Memory { size, .. } => {
                let (segment, offset) = self.memory_location(operand, address)?;
                match size {
                    Size::Byte => self.memory.write_byte(segment, offset, value as u8),
                    Size::Word => self.memory.write_word(segment, offset, value),
                }
                Ok(())
            }
            ResolvedOperand::Immediate { .. } => Err(RuntimeFault::invalid_operand(
                address,
                "an immediate cannot be a destination",
            )),
        }
    }

    fn memory_location(
        &self,
        operand: &ResolvedOperand,
        address: u16,
    ) -> Result<(u16, u16), RuntimeFault> {
        let ResolvedOperand::Memory {
            base,
            index,
            displacement,
            default_segment,
            ..
        } = operand
        else {
            return Err(RuntimeFault::invalid_operand(
                address,
                "expected a memory operand",
            ));
        };

        let mut offset = i64::from(*displacement);
        if let Some(base) = base {
            if !matches!(base, Register::Bx | Register::Bp) {
                return Err(RuntimeFault::invalid_operand(
                    address,
                    "invalid base register in effective address",
                ));
            }
            offset += i64::from(self.registers.read(*base));
        }
        if let Some(index) = index {
            if !matches!(index, Register::Si | Register::Di) {
                return Err(RuntimeFault::invalid_operand(
                    address,
                    "invalid index register in effective address",
                ));
            }
            offset += i64::from(self.registers.read(*index));
        }
        if !default_segment.is_segment() {
            return Err(RuntimeFault::invalid_operand(
                address,
                "default segment is not a segment register",
            ));
        }
        Ok((
            self.registers.read(*default_segment),
            offset.rem_euclid(65_536) as u16,
        ))
    }
}
