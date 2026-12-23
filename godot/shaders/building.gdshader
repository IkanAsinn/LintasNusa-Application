// Houses, stalls and poles. UV2.x = layer, UV2.y = kind of surface
// (0 plain, 0.5 wall in the house's own colour, 1 window glass).
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;

varying float random;
varying vec3 place;
varying flat float kind;

vec3 wall_color(float r) {
	vec3 colors[8] = vec3[](
		vec3(0.88, 0.86, 0.80), vec3(0.62, 0.80, 0.70), vec3(0.90, 0.78, 0.52), vec3(0.58, 0.74, 0.86),
		vec3(0.90, 0.68, 0.56), vec3(0.76, 0.86, 0.60), vec3(0.86, 0.82, 0.88), vec3(0.94, 0.92, 0.88));
	return colors[int(r * 7.99)];
}

void vertex() {
	random = INSTANCE_CUSTOM.y;
	place = VERTEX;
	kind = UV2.y;
}

void fragment() {
	float layer = floor(UV2.x * 8.0);
	// Tiles of two kinds or old metal, whatever the owner could afford.
	bool roof = layer < 2.5;
	if (roof) {
		layer = floor(fract(random * 3.7) * 3.0);
	}
	vec4 color = texture(color_map, vec3(UV, layer));
	vec4 detail = texture(detail_map, vec3(UV, layer));
	vec3 albedo = color.rgb * COLOR.rgb;
	if (kind > 0.25 && kind < 0.75) {
		albedo = color.rgb * pow(wall_color(random), vec3(1.6)) * 0.95;
	}
	// Roofs age differently from house to house.
	if (layer < 1.5) {
		albedo *= mix(vec3(0.60, 0.58, 0.56), vec3(1.05), fract(random * 5.3));
	} else if (roof) {
		float rust = texture(surface_noise, UV * vec2(0.9, 0.12) + random).g;
		albedo = mix(albedo * vec3(0.80, 0.76, 0.72), vec3(0.20, 0.085, 0.040) * (0.6 + detail.a * 0.6),
			smoothstep(0.62 - 0.4 * fract(random * 5.3), 0.95, rust));
	}
	// Dirt splashed up from the ground, and streaks below edges.
	float grime = texture(surface_noise, vec2((place.x + place.z) / 5.0, place.y / 14.0) + random).r;
	float low = smoothstep(1.3, 0.2, place.y + grime * 0.8);
	albedo *= 1.0 - 0.45 * low - 0.22 * smoothstep(0.55, 0.95, grime);
	vec2 slope = (detail.rg * 2.0 - 1.0);
	float roughness = roof ? max(detail.b, 0.62) : detail.b;
	apply_water(albedo, roughness, slope, 0.6, 0.0);
	NORMAL = normalize(NORMAL + vec3(slope * 0.7, 0.0));
	SPECULAR = roof ? 0.22 : 0.4;
	AO = detail.a;
	if (kind > 0.75) {
		albedo = vec3(0.012, 0.016, 0.018);
		roughness = 0.06;
		SPECULAR = 0.6;
		// Most homes have a light on in the evening.
		vec2 pane = floor(place.xz * 0.6);
		float lit = step(0.35, fract(random * 9.7 + dot(pane, vec2(0.37, 0.71))));
		EMISSION = vec3(1.0, 0.70, 0.36) * lit * night * 0.55 * (0.7 + 0.3 * grime);
	}
	ALBEDO = albedo;
	ROUGHNESS = roughness;
}
