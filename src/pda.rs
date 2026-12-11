//! A small generic PDA simulator. The parser does not use this; it exists so
//! the theory can be run next to the real parser (`--pda`, `--compare`).
//!
//! Stack convention: the top of the stack is the **end** of the `Vec`. A
//! transition's `push` list is written top-first, so it is pushed in reverse.
//!
//! The search is a depth-first walk over configurations. It is exact, not
//! heuristic: every reachable configuration is explored at most once, and a
//! configuration is only dropped when the next input symbol cannot possibly
//! be produced by what is left on the stack (see [`Pda::viable`]). That
//! pruning is what keeps the Sipser construction for the full grammar from
//! drowning the demo in dead-end stacks.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::grammar::Grammar;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub from: usize,
    /// `None` means ε.
    pub read: Option<String>,
    /// `None` means ε.
    pub pop: Option<String>,
    pub to: usize,
    /// Right-hand side in top-first order.
    pub push: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Config {
    pub state: usize,
    pub pos: usize,
    /// Top of stack is the last element.
    pub stack: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub config: Config,
    pub transition: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct RunResult {
    pub accepted: bool,
    pub steps: Vec<Step>,
    pub note: Option<String>,
    pub explored: usize,
}

#[derive(Debug, Clone)]
pub struct Pda {
    pub states: Vec<String>,
    pub start: usize,
    pub accepting: BTreeSet<usize>,
    pub transitions: Vec<Transition>,
    /// Grammar information used only for pruning. Empty for hand-built PDAs.
    pub variables: BTreeSet<String>,
    pub nullable: BTreeSet<String>,
    pub first: BTreeMap<String, BTreeSet<String>>,
    pub bottom: String,
}

impl Pda {
    fn apply(&self, config: &Config, transition: &Transition, input: &[String]) -> Option<Config> {
        if let Some(pop) = &transition.pop
            && config.stack.last() != Some(pop)
        {
            return None;
        }
        if let Some(read) = &transition.read
            && input.get(config.pos) != Some(read)
        {
            return None;
        }

        let mut stack = config.stack.clone();
        if transition.pop.is_some() {
            stack.pop();
        }
        for symbol in transition.push.iter().rev() {
            stack.push(symbol.clone());
        }

        let pos = config.pos + usize::from(transition.read.is_some());
        Some(Config {
            state: transition.to,
            pos,
            stack,
        })
    }

    /// Can this stack still consume the remaining input?
    ///
    /// With symbols left, the next input symbol must be in the FIRST set of
    /// the stack. At end of input, everything above the bottom marker must be
    /// nullable so the finish move can pop `$`.
    fn viable(&self, stack: &[String], next: Option<&str>) -> bool {
        match next {
            Some(next) => {
                for symbol in stack.iter().rev() {
                    if symbol == &self.bottom {
                        return false;
                    }
                    if self.variables.contains(symbol) {
                        if self.first.get(symbol).is_some_and(|set| set.contains(next)) {
                            return true;
                        }
                        if !self.nullable.contains(symbol) {
                            return false;
                        }
                    } else {
                        return symbol == next;
                    }
                }
                false
            }
            None => {
                for symbol in stack.iter().rev() {
                    if symbol == &self.bottom {
                        return true;
                    }
                    if !self.nullable.contains(symbol) {
                        return false;
                    }
                }
                true
            }
        }
    }

    /// Nondeterministic search (depth-first). Returns the accepting path when
    /// one exists, otherwise the longest path explored, for the demo table.
    ///
    /// Configurations are stored once in an arena with parent pointers, so a
    /// branch costs one config rather than a clone of its whole history.
    pub fn run(&self, input: &[String], step_limit: usize) -> RunResult {
        struct Node {
            parent: Option<usize>,
            transition: Option<usize>,
        }

        fn reconstruct(nodes: &[Node], configs: &[Config], mut index: usize) -> Vec<Step> {
            let mut steps = Vec::new();
            loop {
                let node = &nodes[index];
                steps.push(Step {
                    config: configs[index].clone(),
                    transition: node.transition,
                });
                match node.parent {
                    Some(parent) => index = parent,
                    None => break,
                }
            }
            steps.reverse();
            steps
        }

        // Group transitions by (source state, popped symbol). A `None` pop is
        // a group of its own. This turns scanning all 115 transitions for
        // every configuration into a couple of small list lookups.
        let mut by_pop: HashMap<(usize, Option<&str>), Vec<usize>> = HashMap::new();
        for (index, transition) in self.transitions.iter().enumerate() {
            by_pop
                .entry((transition.from, transition.pop.as_deref()))
                .or_default()
                .push(index);
        }

        let start = Config {
            state: self.start,
            pos: 0,
            stack: Vec::new(),
        };
        let mut nodes = vec![Node {
            parent: None,
            transition: None,
        }];
        let mut configs = vec![start.clone()];
        let mut index_of: HashMap<Config, usize> = HashMap::from([(start, 0)]);
        let mut frontier = vec![0usize];
        let mut visited: HashSet<usize> = HashSet::new();
        let mut explored = 0usize;
        let mut best = (0usize, 0usize);

        while let Some(index) = frontier.pop() {
            explored += 1;
            if explored > step_limit {
                return RunResult {
                    accepted: false,
                    steps: reconstruct(&nodes, &configs, best.1),
                    note: Some(format!("step limit reached ({step_limit})")),
                    explored,
                };
            }

            let config = configs[index].clone();
            if config.pos >= best.0 {
                best = (config.pos, index);
            }

            if self.accepting.contains(&config.state) && config.pos == input.len() {
                return RunResult {
                    accepted: true,
                    steps: reconstruct(&nodes, &configs, index),
                    note: None,
                    explored,
                };
            }

            let next = input.get(config.pos).map(String::as_str);
            // Only grammar-derived machines can be pruned this way: for a
            // hand-built machine (no variables) the stack symbols mean
            // something else. The start configuration is exempt because it
            // has an empty stack and still has to take its first move.
            if !self.variables.is_empty()
                && !config.stack.is_empty()
                && !self.viable(&config.stack, next)
            {
                continue;
            }
            if !visited.insert(index) {
                continue;
            }

            let mut candidates = Vec::new();
            if let Some(top) = config.stack.last()
                && let Some(list) = by_pop.get(&(config.state, Some(top.as_str())))
            {
                candidates.extend(list.iter().copied());
            }
            if let Some(list) = by_pop.get(&(config.state, None)) {
                candidates.extend(list.iter().copied());
            }

            for transition_index in candidates {
                let transition = &self.transitions[transition_index];
                if let Some(read) = &transition.read
                    && next != Some(read.as_str())
                {
                    continue;
                }
                let Some(successor) = self.apply(&config, transition, input) else {
                    continue;
                };

                if index_of.contains_key(&successor) {
                    // Already discovered from another branch. Its node is on
                    // the frontier or already visited, so nothing to do.
                    continue;
                }

                let next_index = nodes.len();
                nodes.push(Node {
                    parent: Some(index),
                    transition: Some(transition_index),
                });
                configs.push(successor.clone());
                index_of.insert(successor, next_index);
                frontier.push(next_index);
            }
        }

        RunResult {
            accepted: false,
            steps: reconstruct(&nodes, &configs, best.1),
            note: Some("rejected".to_string()),
            explored,
        }
    }

    /// `state | remaining input | stack` table, top of stack first.
    pub fn trace_table(&self, input: &[String], result: &RunResult) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{:<5} {:<10} {:<28} {:<20}\n",
            "step", "state", "remaining", "stack"
        ));
        for (index, step) in result.steps.iter().enumerate() {
            let state = self
                .states
                .get(step.config.state)
                .map(String::as_str)
                .unwrap_or("?");
            let remaining = input[step.config.pos..].join(" ");
            let remaining = if remaining.is_empty() {
                "(none)".to_string()
            } else {
                remaining
            };
            let stack = if step.config.stack.is_empty() {
                "(empty)".to_string()
            } else {
                step.config
                    .stack
                    .iter()
                    .rev()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            out.push_str(&format!(
                "{:<5} {:<10} {:<28} {:<20}\n",
                index, state, remaining, stack
            ));
        }
        out.push('\n');
        out.push_str(&format!(
            "result: {}\n",
            if result.accepted { "ACCEPT" } else { "REJECT" }
        ));
        if let Some(note) = &result.note
            && !result.accepted
        {
            out.push_str(&format!("note: {note}\n"));
        }
        out.push_str(&format!("explored: {} configurations\n", result.explored));
        out
    }
}

/// Bracket matcher as data. It has no grammar, so the pruning sets are empty.
pub fn bracket_pda() -> Pda {
    let transitions = vec![
        Transition {
            from: 0,
            read: None,
            pop: None,
            to: 1,
            push: vec!["$".to_string()],
        },
        Transition {
            from: 1,
            read: Some("(".to_string()),
            pop: None,
            to: 1,
            push: vec!["(".to_string()],
        },
        Transition {
            from: 1,
            read: Some("{".to_string()),
            pop: None,
            to: 1,
            push: vec!["{".to_string()],
        },
        Transition {
            from: 1,
            read: Some(")".to_string()),
            pop: Some("(".to_string()),
            to: 1,
            push: Vec::new(),
        },
        Transition {
            from: 1,
            read: Some("}".to_string()),
            pop: Some("{".to_string()),
            to: 1,
            push: Vec::new(),
        },
        Transition {
            from: 1,
            read: None,
            pop: Some("$".to_string()),
            to: 2,
            push: Vec::new(),
        },
    ];

    Pda {
        states: vec![
            "q_start".to_string(),
            "q_loop".to_string(),
            "q_accept".to_string(),
        ],
        start: 0,
        accepting: [2].into_iter().collect(),
        transitions,
        variables: BTreeSet::new(),
        nullable: BTreeSet::new(),
        first: BTreeMap::new(),
        bottom: "$".to_string(),
    }
}

/// Sipser §2.2 construction: one start move, one rule move per production,
/// one match move per terminal, one finish move.
pub fn pda_from_cfg(grammar: &Grammar) -> Pda {
    let mut transitions = Vec::new();

    // q_start -> q_loop, push the start variable above the bottom marker.
    transitions.push(Transition {
        from: 0,
        read: None,
        pop: None,
        to: 1,
        push: vec![grammar.start.clone(), "$".to_string()],
    });

    for production in &grammar.productions {
        transitions.push(Transition {
            from: 1,
            read: None,
            pop: Some(production.lhs.clone()),
            to: 1,
            push: production.rhs.clone(),
        });
    }

    for terminal in &grammar.terminals {
        transitions.push(Transition {
            from: 1,
            read: Some(terminal.clone()),
            pop: Some(terminal.clone()),
            to: 1,
            push: Vec::new(),
        });
    }

    transitions.push(Transition {
        from: 1,
        read: None,
        pop: Some("$".to_string()),
        to: 2,
        push: Vec::new(),
    });

    Pda {
        states: vec![
            "q_start".to_string(),
            "q_loop".to_string(),
            "q_accept".to_string(),
        ],
        start: 0,
        accepting: [2].into_iter().collect(),
        transitions,
        variables: grammar.variables.clone(),
        nullable: grammar.nullable_set(),
        first: grammar.first_sets(),
        bottom: "$".to_string(),
    }
}
