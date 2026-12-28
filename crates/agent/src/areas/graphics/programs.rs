use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use homepanel_protocol::areas::graphics::Program;

use super::card::Process;

/// Browsers and others run many processes, so those with the same name are one program.
/// Only the short name is shown, because a full command can hold a password.
pub fn group(processes: &[Process], proc: &Path) -> Vec<Program> {
    let mut counted = BTreeSet::new();
    let mut programs: BTreeMap<String, Program> = BTreeMap::new();
    for process in processes {
        let Some(name) = name_of(process.id, proc) else {
            continue;
        };
        let program = programs.entry(name.clone()).or_insert_with(|| Program {
            name,
            work: Vec::new(),
            memory_bytes: None,
        });
        if !program.work.contains(&process.work) {
            program.work.push(process.work);
            program.work.sort();
        }
        // A process that does both kinds of work is listed twice, with the same memory.
        if counted.insert(process.id)
            && let Some(bytes) = process.memory_bytes
        {
            program.memory_bytes = Some(program.memory_bytes.unwrap_or(0) + bytes);
        }
    }

    let mut programs: Vec<_> = programs.into_values().collect();
    programs.sort_by_key(|program| std::cmp::Reverse(program.memory_bytes));

    programs
}

/// None when the process has just ended.
fn name_of(id: u32, proc: &Path) -> Option<String> {
    let name = fs::read_to_string(proc.join(id.to_string()).join("comm")).ok()?;

    Some(name.trim().to_owned())
}
