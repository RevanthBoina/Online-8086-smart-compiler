//! Symbol table for labels and data declarations.
//!
//! Symbol lookup is case-insensitive, matching the rest of the dialect. The
//! source spelling of the first definition is retained for display.

use std::collections::HashMap;

use crate::diagnostics::Span;
use crate::instruction::{SymbolInfo, SymbolKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEntry {
    pub name: String,
    pub address: u16,
    pub kind: SymbolKind,
    pub size: u32,
    pub span: Span,
}

#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    entries: Vec<SymbolEntry>,
    index: HashMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateSymbol<'a> {
    pub existing: &'a SymbolEntry,
}

impl SymbolTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Define a symbol. Returns the existing entry when the name is a duplicate.
    pub fn define(
        &mut self,
        name: &str,
        address: u16,
        kind: SymbolKind,
        size: u32,
        span: Span,
    ) -> Result<(), DuplicateSymbol<'_>> {
        let key = normalize(name);
        if let Some(&position) = self.index.get(&key) {
            return Err(DuplicateSymbol {
                existing: &self.entries[position],
            });
        }

        let position = self.entries.len();
        self.entries.push(SymbolEntry {
            name: name.to_string(),
            address,
            kind,
            size,
            span,
        });
        self.index.insert(key, position);
        Ok(())
    }

    pub fn resolve(&self, name: &str) -> Option<&SymbolEntry> {
        self.index
            .get(&normalize(name))
            .map(|position| &self.entries[*position])
    }

    /// Update metadata for labels that turned out to name data declarations.
    pub fn set_kind_and_size(&mut self, name: &str, kind: SymbolKind, size: u32) {
        if let Some(position) = self.index.get(&normalize(name)).copied() {
            self.entries[position].kind = kind;
            self.entries[position].size = size;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &SymbolEntry> {
        self.entries.iter()
    }

    pub fn info(&self) -> Vec<SymbolInfo> {
        self.entries
            .iter()
            .map(|entry| SymbolInfo {
                name: entry.name.clone(),
                address: entry.address,
                kind: entry.kind,
                size: entry.size,
                span: entry.span,
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn normalize(name: &str) -> String {
    name.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Span;

    fn span(offset: usize) -> Span {
        Span::new(offset, 1, offset as u32 + 1, 1)
    }

    #[test]
    fn resolves_names_case_insensitively() {
        let mut table = SymbolTable::new();
        table
            .define("Start", 4, SymbolKind::Label, 0, span(0))
            .unwrap();
        assert_eq!(table.resolve("START").unwrap().address, 4);
        assert_eq!(table.resolve("start").unwrap().span, span(0));
    }

    #[test]
    fn rejects_duplicate_names_with_different_case() {
        let mut table = SymbolTable::new();
        table
            .define("loop_start", 0, SymbolKind::Label, 0, span(0))
            .unwrap();
        let duplicate = table
            .define("LOOP_START", 2, SymbolKind::Label, 0, span(2))
            .unwrap_err();
        assert_eq!(duplicate.existing.span, span(0));
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn updates_data_labels_with_their_byte_size() {
        let mut table = SymbolTable::new();
        table
            .define("A1", 0, SymbolKind::Label, 0, span(0))
            .unwrap();
        table.set_kind_and_size("A1", SymbolKind::Data, 1);
        let info = table.info();
        assert_eq!(info[0].kind, SymbolKind::Data);
        assert_eq!(info[0].size, 1);
    }
}
