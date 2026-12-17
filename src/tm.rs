//! Small, data-driven Turing machine simulator.
//!
//! Tape is one-way infinite to the right (blank beyond the right end). Moving
//! left at position 0 stays at 0 (Sipser's convention). This is enough for the
//! binary-increment machine used in the report.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    L,
    R,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub write: char,
    pub mv: Move,
    pub next: String,
}

#[derive(Debug, Clone)]
pub struct Machine {
    pub name: String,
    pub states: Vec<String>,
    pub start: String,
    pub accept: String,
    pub reject: String,
    pub blank: char,
    /// (state, read) -> transition
    pub delta: BTreeMap<(String, char), Transition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub state: String,
    pub tape: Vec<char>,
    pub head: usize,
}

#[derive(Debug, Clone)]
pub struct RunResult {
    pub accepted: bool,
    pub halted: bool,
    pub steps: usize,
    pub configs: Vec<Config>,
    pub note: Option<String>,
}

impl Machine {
    pub fn run(&self, input: &str, max_steps: usize) -> RunResult {
        let mut tape: Vec<char> = if input.is_empty() {
            vec![self.blank]
        } else {
            input.chars().collect()
        };
        let mut state = self.start.clone();
        let mut head: usize = 0;
        let mut configs = Vec::new();
        let mut steps = 0usize;

        loop {
            configs.push(Config {
                state: state.clone(),
                tape: tape.clone(),
                head,
            });

            if state == self.accept {
                return RunResult {
                    accepted: true,
                    halted: true,
                    steps,
                    configs,
                    note: None,
                };
            }
            if state == self.reject {
                return RunResult {
                    accepted: false,
                    halted: true,
                    steps,
                    configs,
                    note: None,
                };
            }
            if steps >= max_steps {
                return RunResult {
                    accepted: false,
                    halted: false,
                    steps,
                    configs,
                    note: Some("step limit reached".to_string()),
                };
            }

            if head >= tape.len() {
                tape.push(self.blank);
            }
            let read = tape[head];
            let key = (state.clone(), read);
            let Some(tr) = self.delta.get(&key).cloned() else {
                // Undefined transition -> reject.
                state = self.reject.clone();
                steps += 1;
                configs.push(Config {
                    state: state.clone(),
                    tape: tape.clone(),
                    head,
                });
                return RunResult {
                    accepted: false,
                    halted: true,
                    steps,
                    configs,
                    note: Some(format!("no transition for ({}, {})", key.0, read)),
                };
            };

            tape[head] = tr.write;
            head = match tr.mv {
                Move::R => head + 1,
                Move::L => head.saturating_sub(1),
            };
            state = tr.next;
            steps += 1;
        }
    }
}

pub fn format_config(cfg: &Config, blank: char) -> String {
    // Sipser-style: "u q v" (state written just before the head symbol).
    let mut tape = cfg.tape.clone();
    if tape.is_empty() {
        tape.push(blank);
    }
    if cfg.head >= tape.len() {
        tape.resize(cfg.head + 1, blank);
    }
    let left: String = tape[..cfg.head].iter().collect();
    let head_char = tape[cfg.head];
    let mut right: String = tape[cfg.head + 1..].iter().collect();
    while right.ends_with(blank) {
        right.pop();
    }
    let head_and_right = format!("{head_char}{right}");
    if left.is_empty() {
        format!("{} {}", cfg.state, head_and_right)
    } else {
        format!("{} {} {}", left, cfg.state, head_and_right)
    }
}

pub fn trace_table(machine: &Machine, input: &str, result: &RunResult) -> String {
    let mut out = String::new();
    out.push_str(&format!("machine: {}\n", machine.name));
    out.push_str(&format!("input:   {input}\n"));
    let verdict = if result.accepted {
        "accept"
    } else if result.halted {
        "reject"
    } else {
        "halted (limit)"
    };
    out.push_str(&format!("result:  {verdict} in {} steps\n\n", result.steps));
    out.push_str("configurations:\n");
    for (i, cfg) in result.configs.iter().enumerate() {
        out.push_str(&format!("{:>4}. {}\n", i, format_config(cfg, machine.blank)));
    }
    if let Some(note) = &result.note {
        out.push_str(&format!("\nnote: {note}\n"));
    }
    out
}

pub fn increment_machine() -> Machine {
    // Binary increment with a mandatory leading 0 pad.
    // Alphabet {0,1}, blank '_'. Accepts padded binary numbers and increments by 1.
    let mut delta = BTreeMap::new();
    let t = |write: char, mv: Move, next: &str| Transition {
        write,
        mv,
        next: next.to_string(),
    };

    // q0: check leading pad is 0
    delta.insert(("q0".into(), '0'), t('0', Move::R, "q1"));

    // q1: scan right to end
    delta.insert(("q1".into(), '0'), t('0', Move::R, "q1"));
    delta.insert(("q1".into(), '1'), t('1', Move::R, "q1"));
    delta.insert(("q1".into(), '_'), t('_', Move::L, "q2"));

    // q2: carry
    delta.insert(("q2".into(), '1'), t('0', Move::L, "q2"));
    delta.insert(("q2".into(), '0'), t('1', Move::L, "q_accept"));

    // anything else -> undefined (reject)

    Machine {
        name: "binary-increment".to_string(),
        states: vec![
            "q0".into(),
            "q1".into(),
            "q2".into(),
            "q_accept".into(),
            "q_reject".into(),
        ],
        start: "q0".into(),
        accept: "q_accept".into(),
        reject: "q_reject".into(),
        blank: '_',
        delta,
    }
}

pub fn get_machine(name: &str) -> Option<Machine> {
    match name {
        "increment" => Some(increment_machine()),
        _ => None,
    }
}
