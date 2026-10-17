use std::collections::{BTreeMap, BTreeSet};

use crate::action::{ActionData, PushValue, mnemonic};
use crate::file::GfxFile;

/// What an ActionScript VM has to implement, measured over a set of movies.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Coverage {
    pub blocks: usize,
    pub actions: usize,
    /// Opcode -> occurrences (`End` included).
    pub opcodes: BTreeMap<u8, usize>,
    /// Push value kinds ("constant8", "register", "int"...).
    pub push_kinds: BTreeMap<&'static str, usize>,
    pub constant_pools: usize,
    pub largest_pool: usize,
    pub pool_strings: BTreeSet<String>,
    pub push_strings: BTreeSet<String>,
    /// Names of named function definitions, with their number of definitions.
    pub function_names: BTreeMap<String, usize>,
    pub anonymous_functions: usize,
}

impl Coverage {
    pub fn add(&mut self, f: &GfxFile) {
        for (_, block) in f.action_blocks() {
            self.blocks += 1;
            for a in block {
                self.actions += 1;
                *self.opcodes.entry(a.code).or_default() += 1;
                match &a.data {
                    ActionData::ConstantPool(p) => {
                        self.constant_pools += 1;
                        self.largest_pool = self.largest_pool.max(p.len());
                        self.pool_strings.extend(p.iter().cloned());
                    }
                    ActionData::Push(v) => {
                        for x in v {
                            let k = match x {
                                PushValue::Str(s) => {
                                    self.push_strings.insert(s.clone());
                                    "string"
                                }
                                PushValue::Float(_) => "float",
                                PushValue::Null => "null",
                                PushValue::Undefined => "undefined",
                                PushValue::Register(_) => "register",
                                PushValue::Bool(_) => "bool",
                                PushValue::Double(_) => "double",
                                PushValue::Int(_) => "int",
                                PushValue::Constant(_) => "constant",
                            };
                            *self.push_kinds.entry(k).or_default() += 1;
                        }
                    }
                    ActionData::DefineFunction { name, .. } | ActionData::DefineFunction2 { name, .. } => {
                        if name.is_empty() {
                            self.anonymous_functions += 1;
                        } else {
                            *self.function_names.entry(name.clone()).or_default() += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Opcodes of the AS1/2 instruction set that no movie uses.
    pub fn unused_opcodes(&self) -> Vec<&'static str> {
        (0u8..=255).filter(|c| *c != 0 && !self.opcodes.contains_key(c)).filter_map(mnemonic).collect()
    }
}
