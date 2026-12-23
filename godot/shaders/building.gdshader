// Houses, stalls and poles. UV2.x = layer, UV2.y = kind of surface
// in eighths: 0 plain, 1 never wet, 2 ceramic tiles, 3 prayer carpet, 4 wall in the house's own
// colour, 6 lamp, 8 window glass.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;

varying float random;
varying vec3 place;
varying flat int kind;
varying vec3 facing;

vec3 wall_color(float r) {
	vec3 colors[8] = vec3[](
		vec3(0.88, 0.86, 0.80), vec3(0.62, 0.80, 0.70), vec3(0.90, 0.78, 0.52), vec3(0.58, 0.74, 0.86),
		vec3(0.90, 0.68, 0.56), vec3(0.76, 0.86, 0.60), vec3(0.86, 0.82, 0.88), vec3(0.94, 0.92, 0.88));
	return colors[int(r * 7.99)];
}

void vertex() {
	random = INSTANCE_CUSTOM.y;
	place = VERTEX;
	kind = int(round(UV2.y * 8.0));
	facing = NORMAL;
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
	if (kind == 4) {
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
	bool upright = abs(normalize(facing).y) < 0.6;
	vec2 dirt = upright ? vec2((place.x + place.z) / 5.0, place.y / 14.0) : place.xz / 6.0;
	float grime = texture(surface_noise, dirt + random).r;
	float low = smoothstep(1.3, 0.2, place.y + grime * 0.8);
	albedo *= 1.0 - 0.45 * low - 0.22 * smoothstep(0.55, 0.95, grime);
	vec2 slope = (detail.rg * 2.0 - 1.0);
	float roughness = roof ? max(detail.b, 0.62) : detail.b;
	if (kind == 2) {
		// Tiles of 20 cm with grout between them.
		vec3 side = abs(normalize(facing));
		vec2 p = side.y > 0.6 ? place.xz : (side.x > 0.6 ? place.zy : place.xy);
		vec2 cell = p / 0.20;
		vec2 pixel = max(fwidth(cell), vec2(0.03));
		vec2 line = smoothstep(vec2(0.0), pixel, abs(fract(cell + 0.5) - 0.5) - 0.006);
		float grout = 1.0 - line.x * line.y;
		vec2 id = floor(cell);
		float shade = fract(sin(dot(id, vec2(12.99, 78.23))) * 43758.5);
		albedo = COLOR.rgb * COLOR.rgb * (0.90 + 0.10 * shade) * (1.0 - 0.25 * grime * low);
		albedo = mix(albedo, vec3(0.30, 0.29, 0.27), grout * 0.7 / (1.0 + 6.0 * max(pixel.x, pixel.y)));
		slope = (vec2(shade, fract(shade * 7.3)) - 0.5) * 0.012;
		roughness = mix(0.12, 0.8, grout);
	} else if (kind == 3) {
		// Rows of prayer places, 0.6 by 1.2 m, each with a pointed arch.
		vec2 p = vec2(fract(place.x / 0.6 + 0.5) - 0.5, fract(-place.z / 1.2)) * vec2(0.6, 1.2);
		float pixel = max(length(fwidth(place.xz)), 0.004);
		float arch = 0.22 * sqrt(clamp(1.0 - (0.34 - min(p.y, 0.34)) / 0.24, 0.0, 1.0));
		float inside = smoothstep(-pixel, pixel, arch - abs(p.x)) * smoothstep(1.10 + pixel, 1.10, p.y);
		float inner = smoothstep(-pixel, pixel, arch - 0.022 - abs(p.x)) * smoothstep(1.08 + pixel, 1.08, p.y);
		float row = smoothstep(0.035 + pixel, 0.035, min(p.y, 1.2 - p.y));
		vec3 gold = vec3(0.42, 0.30, 0.10);
		albedo = mix(vec3(0.018, 0.075, 0.042), vec3(0.030, 0.125, 0.068), inner);
		albedo = mix(albedo, gold, max(inside - inner, row) * 0.8);
		float pile = texture(surface_noise, place.xz * 1.7).a;
		albedo *= 0.75 + 0.5 * pile;
		slope = vec2(pile - 0.5) * 0.15;
		roughness = 1.0;
	} else if (kind != 1) {
		apply_water(albedo, roughness, slope, 0.6, 0.0);
	}
	NORMAL = normalize(NORMAL + vec3(slope * 0.7, 0.0));
	SPECULAR = roof ? 0.22 : (kind == 3 ? 0.1 : 0.4);
	AO = detail.a;
	if (kind == 6) {
		albedo = vec3(0.8);
		EMISSION = COLOR.rgb * mix(0.35, 3.2, night);
	}
	if (kind == 8) {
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
