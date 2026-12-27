// Far plants: one upright picture each, chosen from 8 baked sides.
// Instance data: x = row in the atlas, y = random, z = size, w = bottom.
shader_type spatial;
render_mode cull_disabled, diffuse_burley;

#include "plants.gdshaderinc"

uniform sampler2D color_map : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
uniform sampler2D normal_map : filter_linear_mipmap, repeat_disable;

varying float shown;
varying float random;
varying flat vec2 cell_a;
varying flat vec2 cell_b;
varying flat float between;
varying vec3 right;
varying vec3 towards;

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	float scale = length(MODEL_MATRIX[0].xyz);
	float size = INSTANCE_CUSTOM.z * scale;
	random = INSTANCE_CUSTOM.y;
	shown = farness(foot);
	bool shadow = PROJECTION_MATRIX[3][3] > 0.5;
	vec3 to = shadow ? INV_VIEW_MATRIX[2].xyz : INV_VIEW_MATRIX[3].xyz - foot;
	vec3 flat_to = normalize(vec3(to.x, 0.0, to.z) + vec3(1e-4, 0.0, 0.0));
	right = vec3(flat_to.z, 0.0, -flat_to.x);
	towards = flat_to;
	vec3 up = shadow ? normalize(cross(normalize(to), right)) : vec3(0.0, 1.0, 0.0);
	vec3 middle = foot + vec3(0.0, INSTANCE_CUSTOM.w * scale + size * 0.5, 0.0);
	vec3 p = middle + right * (UV.x - 0.5) * size + up * (0.5 - UV.y) * size;
	if (shadow) {
		// Behind the crown, or the two pictures cross and half the tree is dark.
		p -= normalize(to) * size * 0.4;
	}

	vec3 local = transpose(mat3(MODEL_MATRIX)) * flat_to;
	float side = fract(atan(local.x, -local.z) / 6.2831853) * 8.0;
	float first = floor(side);
	between = smoothstep(0.32, 0.68, side - first);
	cell_a = vec2(first, INSTANCE_CUSTOM.x);
	cell_b = vec2(mod(first + 1.0, 8.0), INSTANCE_CUSTOM.x);
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(p, 1.0);
	VERTEX = (inverse(MODEL_MATRIX) * vec4(p, 1.0)).xyz;
	if (shown <= 0.0) {
		POSITION = vec4(0.0, 0.0, -2.0, 1.0);
	}
}

void fragment() {
	if (noise_at(FRAGCOORD.xy) >= shown) {
		discard;
	}
	vec2 inside = clamp(UV, 0.004, 0.996);
	vec2 a = (cell_a + inside) / 8.0;
	vec2 b = (cell_b + inside) / 8.0;
	vec2 dx = dFdx(UV) / 8.0;
	vec2 dy = dFdy(UV) / 8.0;
	vec4 color = mix(textureGrad(color_map, a, dx, dy), textureGrad(color_map, b, dx, dy), between);
	vec3 n = mix(textureGrad(normal_map, a, dx, dy), textureGrad(normal_map, b, dx, dy), between).rgb * 2.0 - 1.0;
	vec2 texels = UV * 256.0;
	float level = max(0.0, 0.5 * log2(max(dot(dFdx(texels), dFdx(texels)), dot(dFdy(texels), dFdy(texels)))));
	ALPHA = color.a * (1.0 + level * 0.30);
	ALPHA_SCISSOR_THRESHOLD = 0.36;
	vec3 normal = normalize(right * n.x + vec3(0.0, n.y, 0.0) + towards * max(n.z, 0.0));
	NORMAL = normalize((VIEW_MATRIX * vec4(normal, 0.0)).xyz);
	float leaf = smoothstep(0.0, 0.03, color.g - color.r);
	ALBEDO = color.rgb * mix(vec3(1.0), leaf_tint(random), leaf) * 1.05;
	BACKLIGHT = ALBEDO * vec3(0.50, 0.56, 0.26) * leaf;
	ROUGHNESS = 0.8;
	SPECULAR = 0.15;
	AO = 0.85;
}
