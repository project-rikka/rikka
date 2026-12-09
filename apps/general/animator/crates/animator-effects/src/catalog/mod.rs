mod composite;
pub(crate) mod material;
mod world;

use rikka_shader_graph::Library;

use crate::recipe::Recipe;

pub(crate) fn recipes(library: &Library) -> Vec<Recipe> {
    let mut recipes = composite::recipes(library);
    recipes.extend(world::recipes(library));
    recipes.extend(material::recipes());
    recipes
}
