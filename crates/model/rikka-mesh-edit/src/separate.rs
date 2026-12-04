use crate::data::KEY_INDEX_NONE;
use crate::error::{Error, Result};
use crate::ids::{EdgeId, NONE, VertId};
use crate::mesh::{EditMesh, Flags};
use crate::sets::IdSet;

impl EditMesh {
    fn new_vert_like(&mut self, vert: u32, copy_select: bool) -> u32 {
        let created = self.alloc_vert(self.positions[vert as usize]);
        self.copy_vert_attrs(vert, created);
        self.vert_data.key_index[created as usize] = KEY_INDEX_NONE;
        if copy_select {
            let selected = self.verts.records[vert as usize]
                .flags
                .contains(Flags::SELECT);
            self.verts.records[created as usize]
                .flags
                .set(Flags::SELECT, selected);
        }
        created
    }

    fn edge_supports_separate(&self, edge: u32) -> bool {
        let lp = self.edges.records[edge as usize].first_loop;
        lp != NONE && self.loops.records[lp as usize].radial_next != lp
    }

    fn separate_edge_raw(&mut self, edge: u32, lp: u32, copy_select: bool) -> u32 {
        let [a, b] = self.edges.records[edge as usize].verts;
        let created = self.alloc_edge(a, b);
        self.copy_edge_attrs(edge, created);
        if copy_select {
            let selected = self.edges.records[edge as usize]
                .flags
                .contains(Flags::SELECT);
            self.edges.records[created as usize]
                .flags
                .set(Flags::SELECT, selected);
        }
        self.radial_remove(edge, lp);
        self.radial_append(created, lp);
        created
    }

    fn separate_vert_fans(&mut self, vert: u32, copy_select: bool) -> Vec<VertId> {
        let mut created = vec![VertId(vert)];
        let total = self.vert_edge_count(VertId(vert));
        if total == 0 {
            return created;
        }
        let mut pending: IdSet<EdgeId> = self.vert_edges(VertId(vert)).collect();
        let mut found = 0;
        loop {
            let start = self.verts.records[vert as usize].edge;
            pending.remove(EdgeId(start));
            let mut fan = Vec::new();
            let mut search = vec![start];
            while let Some(edge) = search.pop() {
                fan.push(edge);
                found += 1;
                for lp in self.edge_loops(EdgeId(edge)) {
                    let adjacent = match self.loops.records[lp.index()].vert == vert {
                        true => self.loops.records[lp.index()].prev,
                        false => self.loops.records[lp.index()].next,
                    };
                    let adjacent_edge = self.loops.records[adjacent as usize].edge;
                    if pending.remove(EdgeId(adjacent_edge)) {
                        search.push(adjacent_edge);
                    }
                }
            }
            if found == total {
                break;
            }
            let new_vert = self.new_vert_like(vert, copy_select);
            for edge in fan.into_iter().rev() {
                self.edge_vert_swap(edge, new_vert, vert);
            }
            created.push(VertId(new_vert));
        }
        created
    }

    pub fn separate_vert(
        &mut self,
        vert: VertId,
        edges: &[EdgeId],
        copy_select: bool,
    ) -> Result<Vec<VertId>> {
        self.check_vert(vert)?;
        for &edge in edges {
            self.check_edge(edge)?;
            if !self.edge_has_vert(edge, vert) {
                return Err(Error::VertNotInEdge(vert, edge));
            }
        }
        let mut separated: Vec<Vec<u32>> = Vec::new();
        for &edge in edges {
            if !self.edge_supports_separate(edge.0) {
                continue;
            }
            let mut group = Vec::new();
            while self.edge_supports_separate(edge.0) {
                let lp = self.edges.records[edge.index()].first_loop;
                let created = self.separate_edge_raw(edge.0, lp, copy_select);
                group.push(created);
            }
            group.reverse();
            group.insert(0, edge.0);
            separated.push(group);
        }
        let verts = self.separate_vert_fans(vert.0, copy_select);
        for group in separated.iter().rev() {
            self.rejoin_separated(group);
        }
        self.touch_topology();
        Ok(verts)
    }

    fn rejoin_separated(&mut self, group: &[u32]) {
        let mut remaining: Vec<u32> = group.to_vec();
        let mut index = 0;
        while index < remaining.len() {
            let original = remaining[index];
            let mut probe = index + 1;
            while probe < remaining.len() {
                let candidate = remaining[probe];
                let same = self.edges.is_alive(original)
                    && self.edges.is_alive(candidate)
                    && self.edges.records[candidate as usize].verts
                        == self.edges.records[original as usize].verts;
                if same {
                    self.splice_edges_raw(original, candidate);
                    remaining.remove(probe);
                } else {
                    probe += 1;
                }
            }
            index += 1;
        }
    }
}
