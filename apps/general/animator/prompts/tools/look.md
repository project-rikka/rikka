+++
name = "Look"

[params]
graph = "A graph to read in full: `world`, `composite` or `material:<name>`."
figure = "A figure or item: its material slots, what each draws and the declared parameters of the graphs it uses."
+++

Reads the look as JSON. Without arguments: every graph, every figure's slots, keyed sockets and the material presets. With `graph`: each node's id, kind, outputs and inputs as a link, a set value or the default, and the problems that keep the graph from compiling.
