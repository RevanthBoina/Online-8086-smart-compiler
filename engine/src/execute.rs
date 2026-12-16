//! The 8086 instruction interpreter.
//!
//! Execution consumes the assembled instruction IR directly. Fetch reads code
//! bytes through the BIU queue for observability, but the operand stream the
//! interpreter applies is the one the assembler resolved. Supported
//! instructions cover the arithmetic, logic, data-movement and control-flow
//! subset in the README.
//! Instructions that the assembler accepts but the interpreter does not yet
//! model produce an explicit [`RuntimeFault::UnsupportedInstruction`] fault
//! rather than being silently skipped.

use crate::cpu::{Cpu, CpuStatus, InputKind, PendingInput};
use crate::faults::RuntimeFault;
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, Mnemonic, Register, ResolvedOperand, Size};

impl Cpu {
    pub(crate) fn execute(
        &mut self,
        instruction: &AssembledInstruction,
    ) -> Result<(), RuntimeFault> {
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
            Mnemonic::Shl
            | Mnemonic::Shr
            | Mnemonic::Sar
            | Mnemonic::Rol
            | Mnemonic::Ror
            | Mnemonic::Rcl
            | Mnemonic::Rcr => self.execute_shift(instruction),
            Mnemonic::Mul | Mnemonic::Imul | Mnemonic::Div | Mnemonic::Idiv => {
                self.execute_mul_div(instruction)
            }
            Mnemonic::Push | Mnemonic::Pop | Mnemonic::Call | Mnemonic::Ret => {
                self.execute_stack(instruction)
            }
            Mnemonic::Pushf => {
                self.push_word(self.flags.to_word());
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Popf => {
                let value = self.pop_word();
                self.flags = Flags::from_word(value);
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Iret => {
                let ip = self.pop_word();
                let cs = self.pop_word();
                let flags = self.pop_word();
                self.ip = ip;
                self.registers.cs = cs;
                self.flags = Flags::from_word(flags);
                self.control_transfer = true;
                Ok(())
            }
            Mnemonic::Cli => {
                self.flags.interrupt = false;
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Sti => {
                self.flags.interrupt = true;
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Cld => {
                self.flags.direction = false;
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Std => {
                self.flags.direction = true;
                self.advance(instruction.size);
                Ok(())
            }
            Mnemonic::Int => self.execute_interrupt(instruction),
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
        }
    }

    // Undefined flags are deliberately preserved. Count is the full 8086 CL,
    // not the five-bit masked count introduced by later processors.
    fn execute_shift(&mut self, ins: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let dest = &ins.operands[0];
        let count = self.read_operand(&ins.operands[1], ins.address)? as u8;
        if count == 0 {
            self.advance(ins.size);
            return Ok(());
        }
        let width = dest.size();
        let bits = if width == Size::Byte { 8 } else { 16 };
        let mask = Flags::width_mask(width) as u16;
        let sign = 1u16 << (bits - 1);
        let original = self.read_operand(dest, ins.address)? & mask;
        let mut value = original;
        for _ in 0..count {
            let old_carry = self.flags.carry;
            match ins.mnemonic {
                Mnemonic::Shl => {
                    self.flags.carry = value & sign != 0;
                    value = (value << 1) & mask;
                }
                Mnemonic::Shr => {
                    self.flags.carry = value & 1 != 0;
                    value >>= 1;
                }
                Mnemonic::Sar => {
                    self.flags.carry = value & 1 != 0;
                    value = (value >> 1) | (value & sign);
                }
                Mnemonic::Rol => {
                    self.flags.carry = value & sign != 0;
                    value = ((value << 1) & mask) | u16::from(self.flags.carry);
                }
                Mnemonic::Ror => {
                    self.flags.carry = value & 1 != 0;
                    value = (value >> 1) | if self.flags.carry { sign } else { 0 };
                }
                Mnemonic::Rcl => {
                    self.flags.carry = value & sign != 0;
                    value = ((value << 1) & mask) | u16::from(old_carry);
                }
                Mnemonic::Rcr => {
                    self.flags.carry = value & 1 != 0;
                    value = (value >> 1) | if old_carry { sign } else { 0 };
                }
                _ => unreachable!(),
            }
        }
        if matches!(ins.mnemonic, Mnemonic::Shl | Mnemonic::Shr | Mnemonic::Sar) {
            self.flags.zero = value == 0;
            self.flags.sign = value & sign != 0;
            self.flags.parity = Flags::even_parity(value as u8);
        }
        if count == 1 {
            self.flags.overflow = match ins.mnemonic {
                Mnemonic::Shl | Mnemonic::Rol | Mnemonic::Rcl => {
                    (value & sign != 0) ^ self.flags.carry
                }
                Mnemonic::Shr => original & sign != 0,
                Mnemonic::Sar => false,
                Mnemonic::Ror | Mnemonic::Rcr => (value & sign != 0) ^ (value & (sign >> 1) != 0),
                _ => unreachable!(),
            };
        }
        self.write_operand(dest, value, ins.address)?;
        self.advance(ins.size);
        Ok(())
    }

    fn execute_mul_div(&mut self, ins: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let op = &ins.operands[0];
        let v = self.read_operand(op, ins.address)?;
        let byte = op.size() == Size::Byte;
        match ins.mnemonic {
            Mnemonic::Mul => {
                let product = if byte {
                    u32::from(self.registers.ax & 0xff) * u32::from(v)
                } else {
                    u32::from(self.registers.ax) * u32::from(v)
                };
                self.registers.ax = product as u16;
                if !byte {
                    self.registers.dx = (product >> 16) as u16;
                }
                self.flags.carry = if byte {
                    product > 0xff
                } else {
                    product > 0xffff
                };
                self.flags.overflow = self.flags.carry;
            }
            Mnemonic::Imul => {
                let product = if byte {
                    i32::from(self.registers.ax as u8 as i8) * i32::from(v as u8 as i8)
                } else {
                    i32::from(self.registers.ax as i16) * i32::from(v as i16)
                };
                self.registers.ax = product as u16;
                if !byte {
                    self.registers.dx = (product >> 16) as u16;
                }
                self.flags.carry = if byte {
                    !(-128..=127).contains(&product)
                } else {
                    !(-32768..=32767).contains(&product)
                };
                self.flags.overflow = self.flags.carry;
            }
            Mnemonic::Div | Mnemonic::Idiv => {
                // Compute in i64 before writing any implicit register, including
                // the signed minimum divided by minus one case.
                let (dividend, divisor, min, max) = match (ins.mnemonic, byte) {
                    (Mnemonic::Div, true) => (i64::from(self.registers.ax), i64::from(v), 0, 255),
                    (Mnemonic::Div, false) => (
                        i64::from(
                            (u32::from(self.registers.dx) << 16) | u32::from(self.registers.ax),
                        ),
                        i64::from(v),
                        0,
                        65535,
                    ),
                    (Mnemonic::Idiv, true) => (
                        i64::from(self.registers.ax as i16),
                        i64::from(v as u8 as i8),
                        -128,
                        127,
                    ),
                    _ => (
                        i64::from(
                            ((u32::from(self.registers.dx) << 16) | u32::from(self.registers.ax))
                                as i32,
                        ),
                        i64::from(v as i16),
                        -32768,
                        32767,
                    ),
                };
                if divisor == 0 {
                    return Err(RuntimeFault::execution_error(
                        ins.address,
                        "division-error",
                        "division by zero",
                    ));
                }
                let quotient = dividend / divisor;
                if quotient < min || quotient > max {
                    return Err(RuntimeFault::execution_error(
                        ins.address,
                        "division-error",
                        "division quotient overflow",
                    ));
                }
                let remainder = dividend % divisor;
                if byte {
                    self.registers.ax = (quotient as u8 as u16) | ((remainder as u8 as u16) << 8);
                } else {
                    self.registers.ax = quotient as u16;
                    self.registers.dx = remainder as u16;
                }
            }
            _ => unreachable!(),
        }
        self.advance(ins.size);
        Ok(())
    }

    fn execute_stack(&mut self, ins: &AssembledInstruction) -> Result<(), RuntimeFault> {
        match ins.mnemonic {
            Mnemonic::Push => {
                let operand = &ins.operands[0];
                let value = if matches!(operand, ResolvedOperand::Register(Register::Sp)) {
                    self.registers.sp.wrapping_sub(2)
                } else {
                    self.read_operand(operand, ins.address)?
                };
                self.push_word(value);
                self.advance(ins.size);
            }
            Mnemonic::Pop => {
                let operand = &ins.operands[0];
                if matches!(operand, ResolvedOperand::Register(Register::Cs)) {
                    return Err(RuntimeFault::UnsupportedInstruction {
                        mnemonic: ins.mnemonic,
                        address: ins.address,
                        location: None,
                    });
                }
                let value = self.memory.read_word(self.registers.ss, self.registers.sp);
                self.registers.sp = self.registers.sp.wrapping_add(2);
                self.write_operand(operand, value, ins.address)?;
                self.advance(ins.size);
            }
            Mnemonic::Call => {
                let target = self.read_operand(&ins.operands[0], ins.address)?;
                self.push_word(self.ip.wrapping_add(ins.size as u16));
                self.ip = target;
                self.control_transfer = true;
            }
            Mnemonic::Ret => {
                let extra = if let Some(op) = ins.operands.first() {
                    self.read_operand(op, ins.address)?
                } else {
                    0
                };
                self.ip = self.memory.read_word(self.registers.ss, self.registers.sp);
                self.control_transfer = true;
                self.registers.sp = self.registers.sp.wrapping_add(2).wrapping_add(extra);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    fn push_word(&mut self, value: u16) {
        self.registers.sp = self.registers.sp.wrapping_sub(2);
        self.memory
            .write_word(self.registers.ss, self.registers.sp, value);
    }

    fn pop_word(&mut self) -> u16 {
        let value = self.memory.read_word(self.registers.ss, self.registers.sp);
        self.registers.sp = self.registers.sp.wrapping_add(2);
        value
    }

    fn execute_interrupt(&mut self, ins: &AssembledInstruction) -> Result<(), RuntimeFault> {
        let vector = self.read_operand(&ins.operands[0], ins.address)?;
        if vector != 0x21 {
            let ivt_address = u32::from(vector as u8) * 4;
            let handler_ip = u16::from_le_bytes([
                self.memory.read_physical_byte(ivt_address),
                self.memory.read_physical_byte(ivt_address + 1),
            ]);
            let handler_cs = u16::from_le_bytes([
                self.memory.read_physical_byte(ivt_address + 2),
                self.memory.read_physical_byte(ivt_address + 3),
            ]);
            if handler_ip == 0 && handler_cs == 0 {
                return Err(RuntimeFault::execution_error(
                    ins.address,
                    "unsupported-interrupt",
                    format!("unsupported interrupt {vector:02X}h"),
                ));
            }
            let flags = self.flags.to_word();
            self.push_word(flags);
            self.flags.interrupt = false;
            self.flags.trap = false;
            let return_cs = self.registers.cs;
            let return_ip = self.ip.wrapping_add(ins.size as u16);
            self.push_word(return_cs);
            self.push_word(return_ip);
            self.registers.cs = handler_cs;
            self.ip = handler_ip;
            self.control_transfer = true;
            return Ok(());
        }
        let function = self.registers.read(Register::Ah);
        match function {
            0x01 | 0x08 => {
                self.pending_request = Some(PendingInput {
                    kind: if function == 0x01 {
                        InputKind::CharWithEcho
                    } else {
                        InputKind::CharWithoutEcho
                    },
                    echo: function == 0x01,
                    max_length: 1,
                    buffer_segment: None,
                    buffer_offset: None,
                    instruction_address: ins.address,
                    initial_bytes: Vec::new(),
                });
                return Ok(());
            }
            0x02 => self
                .output
                .push(self.registers.read(Register::Dl) as u8 as char),
            0x09 => {
                let mut bytes = Vec::new();
                let mut offset = self.registers.dx;
                let mut terminated = false;
                for _ in 0..65536 {
                    let b = self.memory.read_byte(self.registers.ds, offset);
                    if b == b'$' {
                        terminated = true;
                        break;
                    }
                    bytes.push(b);
                    offset = offset.wrapping_add(1);
                }
                if !terminated {
                    return Err(RuntimeFault::execution_error(
                        ins.address,
                        "unterminated-string",
                        "DOS string has no terminator within 64 KiB",
                    ));
                }
                self.output.extend(bytes.into_iter().map(char::from));
            }
            0x0a => {
                let max_len = self.memory.read_byte(self.registers.ds, self.registers.dx);
                if max_len == 0 {
                    self.advance(ins.size);
                    return Ok(());
                }
                let ds = self.registers.ds;
                let dx = self.registers.dx;
                let capacity = usize::from(max_len - 1);
                let existing_len =
                    usize::from(self.memory.read_byte(ds, dx.wrapping_add(1))).min(capacity);
                let mut initial_bytes = Vec::with_capacity(existing_len);
                for index in 0..existing_len {
                    let offset = dx.wrapping_add(2).wrapping_add(index as u16);
                    initial_bytes.push(self.memory.read_byte(ds, offset));
                }
                self.pending_request = Some(PendingInput {
                    kind: InputKind::BufferedLine,
                    echo: true,
                    max_length: capacity,
                    buffer_segment: Some(self.registers.ds),
                    buffer_offset: Some(self.registers.dx),
                    instruction_address: ins.address,
                    initial_bytes,
                });
                return Ok(());
            }
            0x4c => {
                self.exit_code = Some(self.registers.read(Register::Al) as u8);
                self.status = CpuStatus::Terminated;
            }
            _ => {
                return Err(RuntimeFault::execution_error(
                    ins.address,
                    "unsupported-dos-function",
                    format!("unsupported DOS function {function:02X}h"),
                ))
            }
        }
        self.advance(ins.size);
        Ok(())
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
        self.ip = self.read_operand(&instruction.operands[0], instruction.address)?;
        self.control_transfer = true;
        Ok(())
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
                self.control_transfer = true;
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
