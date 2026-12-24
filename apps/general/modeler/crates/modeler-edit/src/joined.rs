use glam::Vec3;
use rikka_mesh_check::Shell;

/// Several surfaces as one.
#[derive(Debug, Default)]
pub(crate) struct Joined {
    positions: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

impl Joined {
    pub(crate) fn add(
        &mut self,
        positions: impl IntoIterator<Item = Vec3>,
        triangles: &[[u32; 3]],
    ) {
        let start = self.positions.len() as u32;
        self.positions.extend(positions);
        let shifted = triangles
            .iter()
            .map(|triangle| triangle.map(|point| point + start));
        self.triangles.extend(shifted);
    }

    pub(crate) fn shell(&self) -> Option<Shell> {
        Shell::new(&self.positions, &self.triangles)
    }
}
