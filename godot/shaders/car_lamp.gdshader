// A lamp behind its cover. `glow` is 0 when it is off.
shader_type spatial;

uniform vec3 color : source_color = vec3(1.0);
uniform vec3 unlit : source_color = vec3(0.5);
instance uniform float glow = 0.0;

void fragment() {
	ALBEDO = unlit;
	ROUGHNESS = 0.12;
	SPECULAR = 0.6;
	EMISSION = color * glow;
}
