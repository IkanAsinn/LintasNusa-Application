// Leaves of nearby plants. Vertex colour: r = light, g = sway, b = phase.
shader_type spatial;
render_mode cull_disabled, diffuse_burley;

#include "plants.gdshaderinc"

uniform sampler2D color_map : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
uniform sampler2D normal_map : filter_linear_mipmap, repeat_disable;

varying float hidden;
varying float random;

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	hidden = farness(foot);
	random = INSTANCE_CUSTOM.y;
	if (hidden >= 1.0) {
		VERTEX = vec3(0.0);
	}
	float t = TIME * (0.9 + 0.5 * random) + random * 40.0;
	float gust = 0.55 + 0.45 * sin(TIME * 0.37 + foot.x * 0.03 + foot.z * 0.02);
	vec3 lean = vec3(sin(t) + 0.8, 0.0, cos(t * 0.83)) * 0.11;
	vec3 flutter = vec3(sin(t * 4.1 + COLOR.b * 40.0), sin(t * 5.3 + COLOR.b * 63.0), cos(t * 4.7 + COLOR.b * 21.0)) * 0.035;
	VERTEX += (lean * COLOR.g * VERTEX.y * 0.16 + flutter * COLOR.g) * wind * gust * 3.0;
}

void fragment() {
	if (noise_at(FRAGCOORD.xy) < hidden) {
		discard;
	}
	vec4 color = texture(color_map, UV);
	// Smaller mipmaps lose coverage; give it back so crowns stay full.
	vec2 texels = UV * vec2(textureSize(color_map, 0));
	float level = max(0.0, 0.5 * log2(max(dot(dFdx(texels), dFdx(texels)), dot(dFdy(texels), dFdy(texels)))));
	ALPHA = color.a * (1.0 + level * 0.28);
	ALPHA_SCISSOR_THRESHOLD = 0.42;
	// The normals already face outwards; undo the flip of back faces.
	vec3 n = FRONT_FACING ? NORMAL : -NORMAL;
	vec3 detail = texture(normal_map, UV).rgb * 2.0 - 1.0;
	NORMAL = normalize(n + vec3(detail.xy, 0.0) * 0.55);
	float light = COLOR.r;
	ALBEDO = color.rgb * leaf_tint(random) * mix(0.35, 1.15, light);
	BACKLIGHT = ALBEDO * vec3(0.62, 0.70, 0.32) * light;
	ROUGHNESS = mix(0.62, 0.38, wetness);
	SPECULAR = 0.35 * light;
	AO = mix(0.35, 1.0, light);
	AO_LIGHT_AFFECT = 0.25;
}
