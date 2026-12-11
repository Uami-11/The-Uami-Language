//! The grammar as data, plus FIRST/FOLLOW and the LL(1) check. The same data
//! builds the parser's reference PDA, so the grammar cannot drift between the
//! parser, the simulator, and the document.

use std::collections::{BTreeMap, BTreeSet};

pub const FULL_SRC: &str = include_str!("../grammar/full.txt");
pub const MINI_SRC: &str = include_str!("../grammar/mini.txt");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Production {
    pub lhs: String,
    pub rhs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Grammar {
    pub start: String,
    pub productions: Vec<Production>,
    pub variables: BTreeSet<String>,
    pub terminals: BTreeSet<String>,
}

impl Grammar {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut productions = Vec::new();

        for (number, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (lhs, rhs) = line
                .split_once("->")
                .ok_or_else(|| format!("line {}: missing '->'", number + 1))?;
            let lhs = lhs.trim();
            if lhs.is_empty() {
                return Err(format!("line {}: empty left-hand side", number + 1));
            }

            let mut rhs_symbols = Vec::new();
            for token in rhs.split_whitespace() {
                if token == "|" {
                    productions.push(Production {
                        lhs: lhs.to_string(),
                        rhs: std::mem::take(&mut rhs_symbols),
                    });
                } else if token != "eps" {
                    rhs_symbols.push(token.to_string());
                }
            }
            productions.push(Production {
                lhs: lhs.to_string(),
                rhs: rhs_symbols,
            });
        }

        if productions.is_empty() {
            return Err("grammar has no productions".to_string());
        }

        let variables: BTreeSet<String> = productions.iter().map(|p| p.lhs.clone()).collect();
        let terminals: BTreeSet<String> = productions
            .iter()
            .flat_map(|p| p.rhs.iter())
            .filter(|symbol| !variables.contains(*symbol))
            .cloned()
            .collect();
        let start = productions[0].lhs.clone();

        Ok(Self {
            start,
            productions,
            variables,
            terminals,
        })
    }

    pub fn production_count(&self) -> usize {
        self.productions.len()
    }

    pub fn variable_count(&self) -> usize {
        self.variables.len()
    }

    pub fn terminal_count(&self) -> usize {
        self.terminals.len()
    }

    pub fn nullable_set(&self) -> BTreeSet<String> {
        let mut nullable = BTreeSet::new();
        loop {
            let mut changed = false;
            for production in &self.productions {
                if production
                    .rhs
                    .iter()
                    .all(|symbol| nullable.contains(symbol))
                    && nullable.insert(production.lhs.clone())
                {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        nullable
    }

    pub fn first_sets(&self) -> BTreeMap<String, BTreeSet<String>> {
        let nullable = self.nullable_set();
        let mut first: BTreeMap<String, BTreeSet<String>> = self
            .variables
            .iter()
            .map(|variable| (variable.clone(), BTreeSet::new()))
            .collect();

        loop {
            let mut changed = false;
            for production in &self.productions {
                let (sequence_first, _) =
                    first_of_sequence(&production.rhs, &nullable, &first, &self.variables);
                let entry = first.get_mut(&production.lhs).unwrap();
                for symbol in sequence_first {
                    if entry.insert(symbol) {
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }

        first
    }

    pub fn follow_sets(&self) -> BTreeMap<String, BTreeSet<String>> {
        let nullable = self.nullable_set();
        let first = self.first_sets();
        let mut follow: BTreeMap<String, BTreeSet<String>> = self
            .variables
            .iter()
            .map(|variable| (variable.clone(), BTreeSet::new()))
            .collect();
        follow.get_mut(&self.start).unwrap().insert("$".to_string());

        loop {
            let mut changed = false;
            for production in &self.productions {
                for (index, symbol) in production.rhs.iter().enumerate() {
                    if !self.variables.contains(symbol) {
                        continue;
                    }

                    let rest = &production.rhs[index + 1..];
                    let (rest_first, rest_nullable) =
                        first_of_sequence(rest, &nullable, &first, &self.variables);
                    {
                        let entry = follow.get_mut(symbol).unwrap();
                        for terminal in &rest_first {
                            if entry.insert(terminal.clone()) {
                                changed = true;
                            }
                        }
                    }

                    if rest_nullable {
                        let lhs_follow = follow.get(&production.lhs).unwrap().clone();
                        let entry = follow.get_mut(symbol).unwrap();
                        for terminal in lhs_follow {
                            if entry.insert(terminal) {
                                changed = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        follow
    }

    /// Empty means the grammar is LL(1). Otherwise each entry names a conflict.
    pub fn ll1_conflicts(&self) -> Vec<String> {
        let nullable = self.nullable_set();
        let first = self.first_sets();
        let follow = self.follow_sets();
        let mut conflicts = Vec::new();

        for variable in &self.variables {
            let alternatives: Vec<&Production> = self
                .productions
                .iter()
                .filter(|production| &production.lhs == variable)
                .collect();

            for left_index in 0..alternatives.len() {
                for right_index in (left_index + 1)..alternatives.len() {
                    let (left_first, left_nullable) = first_of_sequence(
                        &alternatives[left_index].rhs,
                        &nullable,
                        &first,
                        &self.variables,
                    );
                    let (right_first, right_nullable) = first_of_sequence(
                        &alternatives[right_index].rhs,
                        &nullable,
                        &first,
                        &self.variables,
                    );

                    let overlap: Vec<String> =
                        left_first.intersection(&right_first).cloned().collect();
                    if !overlap.is_empty() {
                        conflicts.push(format!(
                            "{variable}: alternative FIRST sets overlap on {overlap:?}"
                        ));
                    }

                    let variable_follow = follow.get(variable).unwrap();
                    if left_nullable {
                        let clash: Vec<String> =
                            right_first.intersection(variable_follow).cloned().collect();
                        if !clash.is_empty() {
                            conflicts.push(format!(
                                "{variable}: nullable alternative meets FOLLOW on {clash:?}"
                            ));
                        }
                    }
                    if right_nullable {
                        let clash: Vec<String> =
                            left_first.intersection(variable_follow).cloned().collect();
                        if !clash.is_empty() {
                            conflicts.push(format!(
                                "{variable}: nullable alternative meets FOLLOW on {clash:?}"
                            ));
                        }
                    }
                }
            }
        }

        conflicts
    }
}

fn first_of_sequence(
    sequence: &[String],
    nullable: &BTreeSet<String>,
    first: &BTreeMap<String, BTreeSet<String>>,
    variables: &BTreeSet<String>,
) -> (BTreeSet<String>, bool) {
    let mut result = BTreeSet::new();

    for symbol in sequence {
        if variables.contains(symbol) {
            if let Some(set) = first.get(symbol) {
                result.extend(set.iter().cloned());
            }
            if !nullable.contains(symbol) {
                return (result, false);
            }
        } else {
            result.insert(symbol.clone());
            return (result, false);
        }
    }

    (result, true)
}

pub fn full() -> Grammar {
    Grammar::parse(FULL_SRC).expect("embedded full grammar is valid")
}

pub fn mini() -> Grammar {
    Grammar::parse(MINI_SRC).expect("embedded mini grammar is valid")
}
