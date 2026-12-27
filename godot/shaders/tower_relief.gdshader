// Balconies, ledges and piers of towers close by. See tower.gdshader.
shader_type spatial;

#include "tower.gdshaderinc"

global uniform sampler2D surface_noise : filter_linear_mipmap_anisotropic, repeat_enable;

varying flat vec4 info;
varying vec3 place;

void vertex() {
	info = INSTANCE_CUSTOM;
	place = VERTEX * vec3(length(MODEL_MATRIX[0].xyz), length(MODEL_MATRIX[1].xyz), length(MODEL_MATRIX[2].xyz));
}

void fragment() {
	int kind = int(info.x) % 4;
	vec3 paint = pow(wall_paint(kind, info.y), vec3(1.5));
	float y = info.z + place.y;
	float grime = texture(surface_noise, vec2((place.x + place.z) / 11.0, y / 37.0) + info.y).g;
	// Rain runs down from the upper edge of a slab.
	float run = texture(surface_noise, vec2((place.x + place.z) / 2.3, y / 60.0)).r;
	ALBEDO = paint * (0.95 + 0.35 * grime) * mix(1.0, 0.72, smoothstep(0.5, 0.9, run));
	ROUGHNESS = 0.85;
	SPECULAR = 0.3;
}
