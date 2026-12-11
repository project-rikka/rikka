use animator_geometry::{Filter, PosedMesh};
use animator_screen::{Corner, Surface};
use rikka_model::{Instance, MaterialId};

pub(super) fn surface_of(instance: &Instance, material: MaterialId) -> Option<Surface> {
    let posed = PosedMesh::new(instance, Filter::Only(material));
    let triangles = posed.triangles().iter().map(|triangle| {
        triangle.corners.map(|corner| {
            Corner::new(
                posed.points()[corner as usize],
                posed.uvs()[corner as usize],
            )
        })
    });
    Surface::measure(triangles)
}
