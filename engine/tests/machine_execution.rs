use assembly_engine::{
    assemble,
    execution::{ExecutionSession, ExecutionStatus},
    Cpu,
};

fn cpu(source: &str) -> Cpu {
    let result = assemble(source);
    assert!(result.succeeded(), "{:?}", result.diagnostics);
    Cpu::new(result.program.unwrap())
}

#[test]
fn executes_bytes_loaded_into_memory() {
    let mut machine = cpu("MOV AX, 1234h\nMOV BX, 2\nADD AX, BX\nHLT");
    assert_eq!(
        (0..9)
            .map(|i| machine.memory.read_byte(0, i))
            .collect::<Vec<_>>(),
        [0xb8, 0x34, 0x12, 0xbb, 2, 0, 0x01, 0xd8, 0xf4]
    );
    machine.memory.write_byte(0, 1, 0x78);
    machine.step().unwrap();
    assert_eq!(machine.registers.ax, 0x1278);
    assert_eq!(machine.pipeline.bytes, [0xb8, 0x78, 0x12]);
    assert_eq!(
        machine
            .pipeline
            .queue
            .entries
            .iter()
            .map(|e| e.byte)
            .collect::<Vec<_>>(),
        [0xbb, 2, 0, 0x01, 0xd8]
    );
    assert_eq!(machine.pipeline.queue.next_fetch_offset, 8);
}

#[test]
fn taken_branch_flushes_and_untaken_branch_keeps_queue() {
    let mut machine = cpu("MOV AX, 1\nJMP target\nMOV BX, 0BADh\ntarget: MOV CX, 2\nHLT");
    machine.step().unwrap();
    machine.step().unwrap();
    assert_eq!(
        machine.pipeline.queue.last_flush.as_ref().unwrap().target,
        machine.ip
    );
    assert!(machine.pipeline.queue.entries.is_empty());
    machine.step().unwrap();
    assert_eq!(machine.registers.cx, 2);
    assert_eq!(machine.registers.bx, 0);
    let mut other = cpu("MOV AX, 1\nCMP AX, 1\nJNE target\nMOV BX, 2\ntarget: HLT");
    other.step().unwrap();
    other.step().unwrap();
    other.step().unwrap();
    assert!(other.pipeline.queue.last_flush.is_none());
    assert_eq!(other.pipeline.queue.entries.front().unwrap().ip, other.ip);
}

#[test]
fn rewind_restores_the_pipeline_snapshot() {
    let result = assemble("MOV AX, 1\nMOV BX, 2\nHLT");
    let mut session = ExecutionSession::new(result.program.unwrap());
    session.step().unwrap();
    let before = session.cpu().pipeline.clone();
    session.step().unwrap();
    assert!(session.step_back());
    assert_eq!(session.cpu().pipeline, before);
    assert_eq!(session.status(), ExecutionStatus::Paused);
}
