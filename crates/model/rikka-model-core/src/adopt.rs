use crate::animation::AnimationId;
use crate::camera::CameraId;
use crate::light::LightId;
use crate::material::MaterialId;
use crate::mesh::MeshId;
use crate::model::Model;
use crate::node::NodeId;
use crate::skin::SkinId;
use crate::texture::{ImageId, TextureId};

impl Model {
    pub fn adopt(
        &mut self,
        part: Model,
        parent: Option<NodeId>,
        animation: AnimationId,
    ) -> Vec<NodeId> {
        let node = shift(self.nodes.len(), NodeId);
        let mesh = shift(self.meshes.len(), MeshId);
        let material = shift(self.materials.len(), MaterialId);
        let texture = shift(self.textures.len(), TextureId);
        let image = shift(self.images.len(), ImageId);
        let skin = shift(self.skins.len(), SkinId);
        let camera = shift(self.cameras.len(), CameraId);
        let light = shift(self.lights.len(), LightId);
        let adopted: Vec<NodeId> = (0..part.nodes.len()).map(|at| node(at as u32)).collect();

        for mut placed in part.nodes {
            placed.parent = placed.parent.map(|held| node(held.0)).or(parent);
            for child in &mut placed.children {
                *child = node(child.0);
            }
            placed.mesh = placed.mesh.map(|held| mesh(held.0));
            placed.skin = placed.skin.map(|held| skin(held.0));
            placed.camera = placed.camera.map(|held| camera(held.0));
            placed.light = placed.light.map(|held| light(held.0));
            self.nodes.push(placed);
        }
        for root in part.roots {
            let root = node(root.0);
            match parent {
                Some(parent) => self.nodes[parent.index()].children.push(root),
                None => self.roots.push(root),
            }
        }
        for mut held in part.meshes {
            for submesh in &mut held.submeshes {
                submesh.material = submesh.material.map(|id| material(id.0));
            }
            self.meshes.push(held);
        }
        for mut held in part.materials {
            for slot in held.textures.each_mut() {
                *slot = slot.map(|id| texture(id.0));
            }
            self.materials.push(held);
        }
        for mut held in part.textures {
            held.image = image(held.image.0);
            self.textures.push(held);
        }
        self.images.extend(part.images);
        for mut held in part.skins {
            for joint in &mut held.joints {
                *joint = node(joint.0);
            }
            held.skeleton = held.skeleton.map(|id| node(id.0));
            self.skins.push(held);
        }
        self.cameras.extend(part.cameras);
        self.lights.extend(part.lights);
        for held in part.animations {
            self.animations[animation.index()]
                .channels
                .extend(held.channels.into_iter().map(|mut channel| {
                    channel.target = node(channel.target.0);
                    channel
                }));
        }
        self.property_channels
            .extend(part.property_channels.into_iter().map(|mut channel| {
                channel.animation = animation;
                channel.target = node(channel.target.0);
                channel
            }));
        adopted
    }
}

fn shift<T>(offset: usize, id: impl Fn(u32) -> T) -> impl Fn(u32) -> T {
    move |index| id(index + offset as u32)
}
