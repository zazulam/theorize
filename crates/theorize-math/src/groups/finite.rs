//! [`FiniteGroup`]: a small group given by its multiplication table.

use std::collections::HashMap;

use serde::Serialize;

use super::{Bits, GroupError, MAX_ORDER, Perm};

/// A finite group of order at most [`MAX_ORDER`], with elements indexed `0..n`.
///
/// Holds v1's data: the multiplication table `T[i·n + j] = i·j`, the identity, inverses,
/// element orders, labels, a default generating set (used for Cayley graphs and normality
/// tests) and the display name. Index arguments to methods must be `< n` (they index the
/// table and panic otherwise, like slice indexing); constructors validate their input.
#[derive(Clone, Debug, Serialize)]
pub struct FiniteGroup {
    pub(crate) name: String,
    pub(crate) n: usize,
    pub(crate) table: Vec<u16>,
    pub(crate) identity: usize,
    pub(crate) inverses: Vec<u16>,
    pub(crate) orders: Vec<u32>,
    pub(crate) labels: Vec<String>,
    pub(crate) generators: Vec<usize>,
    /// Written additively (`Zₙ` and products of them): labels like `3`, operation `+`.
    pub(crate) additive: bool,
    /// For permutation groups: the permutation of each element.
    #[serde(skip)]
    pub(crate) perms: Option<Vec<Perm>>,
    /// For direct products: the two factors (used by the product layout).
    #[serde(skip)]
    pub(crate) factors: Option<Box<(FiniteGroup, FiniteGroup)>>,
    #[serde(skip)]
    pub(crate) by_label: HashMap<String, usize>,
}

/// Loose spelling of a label: no spaces, ASCII `^k` as superscripts, `-` as `−`.
pub(crate) fn normalise_label(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '*' && *c != '·')
        .peekable();
    while let Some(c) = chars.next() {
        match c {
            '^' => {
                let mut num = String::new();
                if chars.peek() == Some(&'-') || chars.peek() == Some(&'−') {
                    chars.next();
                    num.push('-');
                }
                while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                    num.push(*d);
                    chars.next();
                }
                if let Ok(k) = num.parse::<i64>() {
                    out.push_str(&super::sup(k));
                } else {
                    out.push('^');
                    out.push_str(&num);
                }
            }
            '-' => out.push('−'),
            c => out.push(c),
        }
    }
    out
}

impl FiniteGroup {
    /// Completes a group from a table known to be a group table (v1's `finish`).
    pub(crate) fn finish(
        name: String,
        n: usize,
        table: Vec<u16>,
        labels: Vec<String>,
        generators: Vec<usize>,
        additive: bool,
    ) -> Self {
        let identity = (0..n)
            .find(|&i| (0..n).all(|j| table[i * n + j] as usize == j))
            .expect("a group table has an identity");
        let mut inverses = vec![0u16; n];
        for i in 0..n {
            let row = &table[i * n..(i + 1) * n];
            inverses[i] = row
                .iter()
                .position(|&x| x as usize == identity)
                .expect("Latin square") as u16;
        }
        let mut orders = vec![0u32; n];
        for i in 0..n {
            let (mut x, mut k) = (i, 1u32);
            while x != identity {
                x = table[x * n + i] as usize;
                k += 1;
            }
            orders[i] = k;
        }
        let mut gens = Vec::new();
        for g in generators {
            if g < n && g != identity && !gens.contains(&g) {
                gens.push(g);
            }
        }
        let mut g = FiniteGroup {
            name,
            n,
            table,
            identity,
            inverses,
            orders,
            labels,
            generators: gens,
            additive,
            perms: None,
            factors: None,
            by_label: HashMap::new(),
        };
        g.index_labels();
        g
    }

    pub(crate) fn index_labels(&mut self) {
        let mut m = HashMap::new();
        for (i, l) in self.labels.iter().enumerate() {
            m.entry(l.clone()).or_insert(i);
        }
        for (i, l) in self.labels.iter().enumerate() {
            m.entry(normalise_label(l)).or_insert(i);
        }
        self.by_label = m;
    }

    /// A group from an explicit multiplication table (`table[i·n + j] = i·j`) and labels.
    ///
    /// Checks that the table is a Latin square with an identity and is associative (Light's
    /// test over a generating set, `O(n² · gens)`), then picks a small generating set greedily.
    pub fn from_table(
        name: impl Into<String>,
        table: &[usize],
        labels: Vec<String>,
    ) -> Result<Self, GroupError> {
        let n = labels.len();
        if n == 0 {
            return Err(GroupError::InvalidTable(
                "a group has at least one element".into(),
            ));
        }
        if n > MAX_ORDER {
            return Err(GroupError::TooLarge {
                order: n.to_string(),
                max: MAX_ORDER,
            });
        }
        if table.len() != n * n {
            return Err(GroupError::InvalidTable(format!(
                "{n} labels need a table with {} entries, not {}",
                n * n,
                table.len()
            )));
        }
        if let Some(&x) = table.iter().find(|&&x| x >= n) {
            return Err(GroupError::InvalidTable(format!(
                "entry {x} is not an element index"
            )));
        }
        for i in 0..n {
            let mut row = Bits::new(n);
            let mut col = Bits::new(n);
            for j in 0..n {
                if !row.insert(table[i * n + j]) || !col.insert(table[j * n + i]) {
                    return Err(GroupError::InvalidTable(format!(
                        "row or column {i} repeats an element, so the table is not a Latin square"
                    )));
                }
            }
        }
        let Some(e) =
            (0..n).find(|&i| (0..n).all(|j| table[i * n + j] == j && table[j * n + i] == j))
        else {
            return Err(GroupError::InvalidTable(
                "there is no identity element".into(),
            ));
        };
        // greedy generators: add the first element outside the closure so far
        let t16: Vec<u16> = table.iter().map(|&x| x as u16).collect();
        let mut gens = Vec::new();
        let mut reached = Bits::from_iter(n, [e]);
        let mut list = vec![e];
        while list.len() < n {
            let g = (0..n)
                .find(|&x| !reached.contains(x))
                .expect("not yet closed");
            gens.push(g);
            // closure under right multiplication by all generators so far
            list = vec![e];
            reached = Bits::from_iter(n, [e]);
            let mut q = 0;
            while q < list.len() {
                let x = list[q];
                for &s in &gens {
                    let y = table[x * n + s];
                    if reached.insert(y) {
                        list.push(y);
                    }
                }
                q += 1;
                if list.len() > n {
                    break;
                }
            }
        }
        // Light's associativity test: (x·a)·y = x·(a·y) for all x, y and generators a.
        for &a in &gens {
            for x in 0..n {
                let xa = table[x * n + a];
                for y in 0..n {
                    if table[xa * n + y] != table[x * n + table[a * n + y]] {
                        return Err(GroupError::InvalidTable(format!(
                            "not associative: ({x}·{a})·{y} ≠ {x}·({a}·{y})"
                        )));
                    }
                }
            }
        }
        Ok(Self::finish(name.into(), n, t16, labels, gens, false))
    }

    /* ---------- basic accessors ---------- */

    /// Display name, such as `D₄`, `Z₂ × Z₄`, `⟨(1 2 3), (1 2)⟩`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Renames the group (for example after binding it to a variable).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The order `n`.
    pub fn order(&self) -> usize {
        self.n
    }

    /// Index of the identity.
    pub fn identity(&self) -> usize {
        self.identity
    }

    /// The product `a·b` (or `a + b` in additive groups).
    #[inline]
    pub fn mul(&self, a: usize, b: usize) -> usize {
        self.table[a * self.n + b] as usize
    }

    /// The inverse `a⁻¹`.
    #[inline]
    pub fn inv(&self, a: usize) -> usize {
        self.inverses[a] as usize
    }

    /// `a^k` for any integer `k`.
    pub fn pow(&self, a: usize, k: i64) -> usize {
        let o = self.orders[a] as i64;
        let k = k.rem_euclid(o);
        (0..k).fold(self.identity, |x, _| self.mul(x, a))
    }

    /// The conjugate `g·x·g⁻¹`.
    #[inline]
    pub fn conj(&self, g: usize, x: usize) -> usize {
        self.mul(self.mul(g, x), self.inv(g))
    }

    /// The order of the element `a`.
    pub fn element_order(&self, a: usize) -> usize {
        self.orders[a] as usize
    }

    /// Orders of all elements, by index.
    pub fn element_orders(&self) -> Vec<usize> {
        self.orders.iter().map(|&o| o as usize).collect()
    }

    /// The label of element `a`.
    pub fn label(&self, a: usize) -> &str {
        &self.labels[a]
    }

    /// All labels, by index.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// The multiplication table as rows of element indices.
    pub fn table(&self) -> Vec<Vec<usize>> {
        self.table
            .chunks(self.n)
            .map(|r| r.iter().map(|&x| x as usize).collect())
            .collect()
    }

    /// The default generators (edges of the default Cayley graph).
    pub fn generators(&self) -> &[usize] {
        &self.generators
    }

    /// Whether the group is written additively (`Zₙ` and products of them).
    pub fn is_additive(&self) -> bool {
        self.additive
    }

    /// For permutation groups (`Sₙ`, `Aₙ`, groups from generators), the permutation of each element.
    pub fn permutations(&self) -> Option<&[Perm]> {
        self.perms.as_deref()
    }

    /// For direct products, the two factors.
    pub fn factors(&self) -> Option<(&FiniteGroup, &FiniteGroup)> {
        self.factors.as_ref().map(|b| (&b.0, &b.1))
    }

    /// Checks that `a` is an element index.
    pub fn check(&self, a: usize) -> Result<usize, GroupError> {
        if a < self.n {
            Ok(a)
        } else {
            Err(GroupError::ElementOutOfRange {
                index: a,
                order: self.n,
            })
        }
    }

    /// Finds an element from text: its label (exactly, or loosely: `s r^2`, `-i`), cycle
    /// notation in permutation groups, an integer in additive cyclic groups, or a word in
    /// single-letter labels with exponents (`r^2 s`, `ij`, `a^3 x`, `-j`).
    pub fn element(&self, text: &str) -> Option<usize> {
        let t = text.trim();
        if let Some(&i) = self.by_label.get(t) {
            return Some(i);
        }
        if let Some(perms) = &self.perms
            && let Ok(p) = Perm::parse(t)
        {
            return perms.iter().position(|q| *q == p);
        }
        let norm = normalise_label(t);
        if let Some(&i) = self.by_label.get(&norm) {
            return Some(i);
        }
        if matches!(norm.as_str(), "e" | "1" | "id") {
            return Some(self.identity);
        }
        if self.additive
            && self.factors.is_none()
            && let Ok(k) = norm.replace('−', "-").parse::<i64>()
        {
            return self
                .by_label
                .get(&k.rem_euclid(self.n as i64).to_string())
                .copied();
        }
        self.parse_word(&norm)
    }

    /// Words like `r²s`, `−ij` over single-letter labels (after [`normalise_label`]).
    fn parse_word(&self, s: &str) -> Option<usize> {
        let mut chars = s.chars().peekable();
        let mut acc = self.identity;
        if chars.peek() == Some(&'−') {
            chars.next();
            acc = *self.by_label.get("−1")?;
        }
        let mut any = false;
        while let Some(c) = chars.next() {
            if !c.is_alphabetic() {
                return None;
            }
            let x = *self.by_label.get(c.to_string().as_str())?;
            let mut exp = String::new();
            while let Some(&d) = chars.peek() {
                match d {
                    '⁻' => exp.push('-'),
                    _ => match super::SUP.iter().position(|&s| s == d) {
                        Some(v) => exp.push(char::from(b'0' + v as u8)),
                        None => break,
                    },
                }
                chars.next();
            }
            let k: i64 = if exp.is_empty() { 1 } else { exp.parse().ok()? };
            acc = self.mul(acc, self.pow(x, k));
            any = true;
        }
        any.then_some(acc)
    }

    /// Like [`FiniteGroup::element`], with an error naming the group.
    pub fn parse_element(&self, text: &str) -> Result<usize, GroupError> {
        self.element(text).ok_or_else(|| {
            GroupError::Parse(format!(
                "“{}” is not an element of {}",
                text.trim(),
                self.name
            ))
        })
    }
}
