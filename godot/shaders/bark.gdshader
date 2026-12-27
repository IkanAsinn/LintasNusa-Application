// Trunks and limbs of nearby plants.
shader_type spatial;

#include "plants.gdshaderinc"

uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float layer = 1.0;

varying float hidden;

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	hidden = farness(foot);
	if (hidden >= 1.0) {
		VERTEX = vec3(0.0);
	}
	float random = INSTANCE_CUSTOM.y;
	float t = TIME * (0.9 + 0.5 * random) + random * 40.0;
	float gust = 0.55 + 0.45 * sin(TIME * 0.37 + foot.x * 0.03 + foot.z * 0.02);
	VERTEX += vec3(sin(t) + 0.8, 0.0, cos(t * 0.83)) * 0.11 * COLOR.g * VERTEX.y * 0.16 * wind * gust * 3.0;
}

void fragment() {
	if (noise_at(FRAGCOORD.xy) < hidden) {
		discard;
	}
	vec4 color = texture(color_map, vec3(UV, layer));
	vec4 detail = texture(detail_map, vec3(UV, layer));
	ALBEDO = color.rgb * COLOR.r * mix(1.0, 0.55, wetness);
	vec2 slope = detail.rg * 2.0 - 1.0;
	NORMAL = normalize(NORMAL + vec3(slope * 0.8, 0.0));
	ROUGHNESS = mix(detail.b, detail.b * 0.6, wetness);
	AO = detail.a * COLOR.r;
	SPECULAR = 0.3;
}
