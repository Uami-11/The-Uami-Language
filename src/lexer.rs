//! The driver around the DFA: maximal munch, rewind on DEAD, errors on ERR.

use crate::dfa::{self, State};
use crate::token::{LexError, Token, Tokens};

/// One observable action of the machine. `--trace` prints these in order.
#[derive(Debug, Clone, PartialEq)]
pub enum TraceEvent {
    Step {
        index: usize,
        ch: char,
        from: State,
        to: State,
        line: usize,
        col: usize,
    },
    Skip {
        index: usize,
        ch: char,
    },
    Emit {
        token: Token,
    },
    Restart {
        index: usize,
        ch: Option<char>,
    },
    Eof {
        token: Token,
    },
}

#[derive(Debug, Clone)]
pub struct LexResult {
    pub tokens: Vec<Token>,
    pub trace: Vec<TraceEvent>,
}

pub fn tokenize(source: &str) -> Result<LexResult, LexError> {
    // Character indexing (never byte indexing) keeps columns correct for
    // non-ASCII characters. Precomputed positions make rewinding free.
    let chars: Vec<char> = source.chars().collect();
    let mut positions = Vec::with_capacity(chars.len() + 1);
    let (mut line, mut col) = (1usize, 1usize);
    for &c in &chars {
        positions.push((line, col));
        if c == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    positions.push((line, col)); // EOF sentinel

    let mut result = LexResult {
        tokens: Vec::new(),
        trace: Vec::new(),
    };

    let mut i = 0usize;
    let mut state = State::S;
    let mut start = 0usize;
    let mut last_accept: Option<(State, usize)> = None;

    loop {
        if i == chars.len() {
            // Suggested resolution: end of input ends a comment.
            if state == State::Comment {
                // skipped, nothing to emit
            } else if matches!(state, State::StrBody | State::StrEsc) {
                let (l, c) = positions[start];
                return Err(LexError {
                    message: "unterminated string literal".to_string(),
                    line: l,
                    col: c,
                });
            } else if let Some((accept_state, end)) = last_accept {
                emit(
                    &mut result,
                    accept_state,
                    &chars[start..end],
                    positions[start],
                )?;
            }

            let (l, c) = positions[i];
            let eof = Token {
                kind: Tokens::Eof,
                lexeme: String::new(),
                line: l,
                col: c,
            };
            result.trace.push(TraceEvent::Eof { token: eof.clone() });
            result.tokens.push(eof);
            break;
        }

        let ch = chars[i];
        let next = dfa::step(state, dfa::classify(ch));
        let (l, c) = positions[i];
        result.trace.push(TraceEvent::Step {
            index: i,
            ch,
            from: state,
            to: next,
            line: l,
            col: c,
        });
        i += 1;

        match next {
            State::Err => {
                return Err(LexError {
                    message: error_message(state, ch),
                    line: l,
                    col: c,
                });
            }

            State::Dead => {
                let Some((accept_state, end)) = last_accept else {
                    return Err(LexError {
                        message: "internal error: DEAD reached without an accepting state"
                            .to_string(),
                        line: l,
                        col: c,
                    });
                };
                emit(
                    &mut result,
                    accept_state,
                    &chars[start..end],
                    positions[start],
                )?;

                // Maximal munch: give back everything after the last accepted
                // token and re-read the character that stopped us from S.
                i = end;
                state = State::S;
                last_accept = None;
                start = i;
                result.trace.push(TraceEvent::Restart {
                    index: i,
                    ch: chars.get(i).copied(),
                });
            }

            // Whitespace loops on S; a comment ends at S on newline. Both are
            // skipped text, so the next token must not inherit their lexeme.
            State::S => {
                state = State::S;
                last_accept = None;
                start = i;
                result.trace.push(TraceEvent::Skip { index: i, ch });
            }

            // The `//` has won over the shorter `/` token; drop the stale
            // acceptance so EOF cannot emit it.
            State::Comment => {
                state = State::Comment;
                last_accept = None;
            }

            other => {
                state = other;
                if dfa::accepting(other) {
                    last_accept = Some((other, i));
                }
            }
        }
    }

    Ok(result)
}

fn emit(
    result: &mut LexResult,
    state: State,
    lexeme_chars: &[char],
    pos: (usize, usize),
) -> Result<(), LexError> {
    let lexeme: String = lexeme_chars.iter().collect();
    let kind = dfa::token_for(state, &lexeme)
        .expect("only accepting states are emitted")
        .map_err(|message| LexError {
            message,
            line: pos.0,
            col: pos.1,
        })?;
    let token = Token {
        kind,
        lexeme,
        line: pos.0,
        col: pos.1,
    };
    result.trace.push(TraceEvent::Emit {
        token: token.clone(),
    });
    result.tokens.push(token);
    Ok(())
}

fn error_message(state: State, ch: char) -> String {
    match state {
        State::Int if ch.is_alphabetic() || ch == '_' => {
            "a letter or '_' cannot follow digits in a number".to_string()
        }
        State::Amp => "lone '&' is an error; use '&&'".to_string(),
        State::Pipe => "lone '|' is an error; use '||'".to_string(),
        State::StrEsc => format!("unknown escape sequence '\\{ch}'"),
        State::StrBody if ch == '\n' => "newline inside a string literal".to_string(),
        State::S => format!("unexpected character '{ch}'"),
        _ => format!("invalid character '{ch}' after {}", state.name()),
    }
}
