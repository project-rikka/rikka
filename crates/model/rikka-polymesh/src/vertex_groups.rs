use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VertexGroup {
    pub name: String,
    pub locked: bool,
}

impl VertexGroup {
    pub fn new(name: impl Into<String>) -> VertexGroup {
        VertexGroup {
            name: name.into(),
            locked: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Influence {
    pub group: u32,
    pub weight: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VertexWeights {
    offsets: Vec<u32>,
    entries: Vec<Influence>,
}

impl VertexWeights {
    #[must_use]
    pub fn new() -> VertexWeights {
        VertexWeights::default()
    }

    #[must_use]
    pub fn with_rows(rows: usize) -> VertexWeights {
        let mut weights = VertexWeights::new();
        weights.resize(rows);
        weights
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    #[must_use]
    pub fn entries(&self) -> &[Influence] {
        &self.entries
    }

    #[must_use]
    pub fn get(&self, point: usize) -> Option<&[Influence]> {
        let range = self.range(point)?;
        Some(&self.entries[range])
    }

    #[must_use]
    pub fn row(&self, point: usize) -> &[Influence] {
        self.get(point).unwrap_or_else(|| {
            panic!(
                "vertex weight row {point} is out of range for {} rows",
                self.len()
            )
        })
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[Influence]> + '_ {
        self.offsets
            .windows(2)
            .map(|pair| &self.entries[pair[0] as usize..pair[1] as usize])
    }

    #[must_use]
    pub fn weight(&self, point: usize, group: u32) -> f32 {
        self.get(point)
            .and_then(|row| row.iter().find(|influence| influence.group == group))
            .map_or(0.0, |influence| influence.weight)
    }

    pub fn push_row(&mut self, row: impl IntoIterator<Item = Influence>) {
        if self.offsets.is_empty() {
            self.offsets.push(0);
        }
        self.entries.extend(row);
        self.offsets.push(self.entries.len() as u32);
    }

    pub fn push_copy(&mut self, point: usize) {
        let range = self.range(point).unwrap_or(0..0);
        self.entries.extend_from_within(range);
        self.offsets.push(self.entries.len() as u32);
    }

    pub fn resize(&mut self, rows: usize) {
        match rows {
            0 => {
                self.offsets.clear();
                self.entries.clear();
            }
            _ if rows <= self.len() => {
                self.offsets.truncate(rows + 1);
                self.entries.truncate(self.offsets[rows] as usize);
            }
            _ => {
                if self.offsets.is_empty() {
                    self.offsets.push(0);
                }
                let end = self.entries.len() as u32;
                self.offsets.resize(rows + 1, end);
            }
        }
    }

    pub fn set(&mut self, point: usize, group: u32, weight: f32) {
        let range = self.range(point).unwrap_or_else(|| {
            panic!(
                "vertex weight row {point} is out of range for {} rows",
                self.len()
            )
        });
        if let Some(influence) = self.entries[range.clone()]
            .iter_mut()
            .find(|influence| influence.group == group)
        {
            influence.weight = weight;
            return;
        }
        self.entries.insert(range.end, Influence { group, weight });
        for offset in &mut self.offsets[point + 1..] {
            *offset += 1;
        }
    }

    #[must_use]
    pub fn gather(&self, indices: &[u32]) -> VertexWeights {
        if indices.is_empty() {
            return VertexWeights::new();
        }
        let mut offsets = Vec::with_capacity(indices.len() + 1);
        offsets.push(0u32);
        let mut total = 0u32;
        for &index in indices {
            let index = index as usize;
            total += self.offsets[index + 1] - self.offsets[index];
            offsets.push(total);
        }
        let mut entries = Vec::with_capacity(total as usize);
        for &index in indices {
            let index = index as usize;
            entries.extend_from_slice(
                &self.entries[self.offsets[index] as usize..self.offsets[index + 1] as usize],
            );
        }
        VertexWeights { offsets, entries }
    }

    pub fn edit_rows(&mut self, mut edit: impl FnMut(usize, &mut Vec<Influence>)) {
        if self.is_empty() {
            return;
        }
        let mut offsets = Vec::with_capacity(self.offsets.len());
        let mut entries = Vec::with_capacity(self.entries.len());
        let mut row = Vec::new();
        offsets.push(0);
        for (point, current) in self.rows().enumerate() {
            row.clear();
            row.extend_from_slice(current);
            edit(point, &mut row);
            entries.extend_from_slice(&row);
            offsets.push(entries.len() as u32);
        }
        self.offsets = offsets;
        self.entries = entries;
    }

    #[must_use]
    pub fn concat(parts: impl IntoIterator<Item = VertexWeights>) -> VertexWeights {
        let mut joined = VertexWeights::new();
        for part in parts {
            if part.is_empty() {
                continue;
            }
            if joined.offsets.is_empty() {
                joined = part;
                continue;
            }
            let base = joined.entries.len() as u32;
            joined
                .offsets
                .extend(part.offsets[1..].iter().map(|offset| offset + base));
            joined.entries.extend_from_slice(&part.entries);
        }
        joined
    }

    fn range(&self, point: usize) -> Option<Range<usize>> {
        let start = *self.offsets.get(point)?;
        let end = *self.offsets.get(point + 1)?;
        Some(start as usize..end as usize)
    }
}

impl<R: IntoIterator<Item = Influence>> FromIterator<R> for VertexWeights {
    fn from_iter<T: IntoIterator<Item = R>>(rows: T) -> VertexWeights {
        let mut weights = VertexWeights::new();
        for row in rows {
            weights.push_row(row);
        }
        weights
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VertexGroups {
    pub groups: Vec<VertexGroup>,
    pub weights: VertexWeights,
    pub active: Option<usize>,
}

impl VertexGroups {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    #[must_use]
    pub fn has_weights(&self) -> bool {
        !self.weights.is_empty()
    }

    #[must_use]
    pub fn index(&self, name: &str) -> Option<u32> {
        self.groups
            .iter()
            .position(|group| group.name == name)
            .map(|index| index as u32)
    }

    pub fn add(&mut self, name: impl Into<String>) -> u32 {
        let name = name.into();
        if let Some(index) = self.index(&name) {
            return index;
        }
        self.groups.push(VertexGroup::new(name));
        let index = self.groups.len() - 1;
        self.active.get_or_insert(index);
        index as u32
    }

    #[must_use]
    pub fn weight(&self, point: usize, group: u32) -> f32 {
        self.weights.weight(point, group)
    }

    pub fn ensure_weights(&mut self, points: usize) {
        if self.weights.len() != points {
            self.weights.resize(points);
        }
    }

    pub fn set_weight(&mut self, point: usize, group: u32, weight: f32) {
        self.weights.set(point, group, weight);
    }

    pub fn remove_group(&mut self, group: u32) {
        if group as usize >= self.groups.len() {
            return;
        }
        self.groups.remove(group as usize);
        self.weights.edit_rows(|_, influences| {
            influences.retain(|influence| influence.group != group);
            for influence in influences.iter_mut() {
                if influence.group > group {
                    influence.group -= 1;
                }
            }
        });
        self.active = match self.active {
            Some(active) if active == group as usize => {
                (!self.groups.is_empty()).then(|| active.min(self.groups.len() - 1))
            }
            Some(active) if active > group as usize => Some(active - 1),
            other => other,
        };
    }

    pub fn resize(&mut self, points: usize) {
        if self.has_weights() {
            self.weights.resize(points);
        }
    }

    pub fn gather(&mut self, indices: &[u32]) {
        if self.has_weights() {
            self.weights = self.weights.gather(indices);
        }
    }

    pub fn push_copy(&mut self, from: usize) {
        if self.has_weights() {
            self.weights.push_copy(from);
        }
    }

    pub fn push_interpolated(&mut self, sources: &[(u32, f32)]) {
        if self.has_weights() {
            let mut mixed = Vec::new();
            self.mix_into(sources, &mut mixed);
            self.weights.push_row(mixed);
        }
    }

    pub fn mix_into(&self, sources: &[(u32, f32)], mixed: &mut Vec<Influence>) {
        mixed.clear();
        for &(point, share) in sources {
            for influence in self.weights.row(point as usize) {
                let weight = influence.weight * share;
                if weight == 0.0 {
                    continue;
                }
                match mixed
                    .iter_mut()
                    .find(|existing| existing.group == influence.group)
                {
                    Some(existing) => existing.weight += weight,
                    None => mixed.push(Influence {
                        group: influence.group,
                        weight,
                    }),
                }
            }
        }
    }

    pub fn extend_from(&mut self, other: &VertexGroups, points: usize, other_points: usize) {
        let map: Vec<u32> = other
            .groups
            .iter()
            .map(|group| {
                let index = self.add(group.name.clone());
                self.groups[index as usize].locked |= group.locked;
                index
            })
            .collect();
        if !self.has_weights() && !other.has_weights() {
            return;
        }
        self.weights.resize(points);
        match other.has_weights() {
            true => {
                for row in other.weights.rows() {
                    self.weights.push_row(row.iter().filter_map(|influence| {
                        Some(Influence {
                            group: *map.get(influence.group as usize)?,
                            weight: influence.weight,
                        })
                    }));
                }
            }
            false => self.weights.resize(points + other_points),
        }
    }
}
