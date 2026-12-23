// Houses, shops, stalls and poles. UV2.x = layer, UV2.y = kind of surface in
// sixteenths:
//  0 plain, roof layers get the roofing of the house   1 sheet metal or plastic as painted
//  2 never wet          3 the second colour of the house   4 ceramic tiles
//  5 rolling shutter    6 prayer carpet    7 pavement, stretched to its size
//  8 wall in the house's own colour        9 cloth         10 leaves of pot plants
// 12 tube lamp         14 bulb            16 window glass
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
global uniform float wind;
uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;

varying float random;
varying vec3 place;
varying flat int kind;
varying vec3 facing;

// Lime wash and cheap paint: mostly pale, now and then a brave one.
vec3 wall_color(float r) {
	vec3 colors[16] = vec3[](
		vec3(0.90, 0.88, 0.82), vec3(0.60, 0.79, 0.68), vec3(0.93, 0.91, 0.87), vec3(0.88, 0.76, 0.50),
		vec3(0.56, 0.73, 0.85), vec3(0.89, 0.85, 0.74), vec3(0.88, 0.66, 0.54), vec3(0.93, 0.92, 0.89),
		vec3(0.74, 0.83, 0.58), vec3(0.80, 0.79, 0.77), vec3(0.86, 0.72, 0.72), vec3(0.91, 0.87, 0.78),
		vec3(0.46, 0.70, 0.70), vec3(0.85, 0.80, 0.70), vec3(0.93, 0.83, 0.62), vec3(0.70, 0.74, 0.80));
	return colors[int(r * 15.99)];
}

vec3 second_color(float r) {
	vec3 colors[8] = vec3[](
		vec3(0.16, 0.36, 0.26), vec3(0.42, 0.27, 0.18), vec3(0.48, 0.14, 0.12), vec3(0.88, 0.87, 0.83),
		vec3(0.16, 0.27, 0.42), vec3(0.36, 0.36, 0.37), vec3(0.62, 0.38, 0.18), vec3(0.24, 0.48, 0.50));
	return colors[int(r * 7.99)];
}

void vertex() {
	random = INSTANCE_CUSTOM.y;
	place = VERTEX;
	kind = int(round(UV2.y * 16.0));
	facing = NORMAL;
	if (kind == 7) {
		place *= vec3(length(MODEL_MATRIX[0].xyz), length(MODEL_MATRIX[1].xyz), length(MODEL_MATRIX[2].xyz));
	} else if (kind == 9 || kind == 10) {
		float t = TIME * 1.9 + random * 40.0 + (VERTEX.x + VERTEX.z) * 2.3;
		VERTEX += NORMAL * sin(t) * wind * (kind == 9 ? 0.035 : 0.012);
	}
}

void fragment() {
	float layer = floor(UV2.x * 8.0);
	vec3 side = abs(normalize(facing));
	bool upright = side.y < 0.6;
	float across = side.x > side.z ? place.z : place.x;
	float age = fract(random * 5.3);
	// Tiles of two kinds or old metal, whatever the owner could afford.
	bool roof = layer < 2.5 && kind == 0;
	if (roof) {
		layer = floor(fract(random * 3.7) * 3.0);
	}
	vec2 uv = kind == 7 ? place.xz / 3.0 + random * 7.0 : UV;
	vec4 color = texture(color_map, vec3(uv, layer));
	vec4 detail = texture(detail_map, vec3(uv, layer));
	vec3 albedo = color.rgb * COLOR.rgb;
	if (kind == 8) {
		albedo = color.rgb * pow(wall_color(random), vec3(1.6)) * 0.95;
	} else if (kind == 3) {
		albedo = pow(second_color(fract(random * 7.1)), vec3(1.9)) * mix(0.75, 1.15, color.g / 0.45);
	}
	// Roofs age differently from house to house.
	if (roof && layer < 1.5) {
		albedo *= mix(vec3(0.60, 0.58, 0.56), vec3(1.05), age);
		// Single tiles that were fired or replaced differently, and moss.
		vec2 tile = floor(uv * 9.0);
		albedo *= 0.86 + 0.28 * fract(sin(dot(tile, vec2(12.99, 78.23))) * 43758.5);
		float moss = texture(surface_noise, place.xz / 7.0 + random).g * 0.6 + texture(surface_noise, place.xz / 1.3).r * 0.4;
		albedo = mix(albedo, vec3(0.055, 0.062, 0.030) * (0.6 + color.g * 2.0), smoothstep(0.74 - 0.20 * (1.0 - age), 0.92, moss) * 0.75);
	} else if (roof) {
		float rust = texture(surface_noise, UV * vec2(0.9, 0.12) + random).g;
		albedo = mix(albedo * vec3(0.80, 0.76, 0.72), vec3(0.20, 0.085, 0.040) * (0.6 + detail.a * 0.6),
			smoothstep(0.62 - 0.4 * age, 0.95, rust));
	}
	// Rain washes dirt down from eaves and sills; the ground splashes back up.
	vec2 dirt = upright ? vec2(across / 5.0, place.y / 14.0) : place.xz / 6.0;
	float grime = texture(surface_noise, dirt + random).r;
	float low = smoothstep(0.75, 0.05, place.y - 0.35 + (grime - 0.5) * 1.3);
	bool painted = kind == 0 && !roof || kind == 8 || kind == 3;
	if (painted && upright) {
		float run = texture(surface_noise, vec2(across * 0.31 + random * 9.0, place.y * 0.055)).g;
		float top = smoothstep(1.4, 3.4, place.y);
		float streak = smoothstep(0.55, 0.95, run * 0.75 + grime * 0.35) * (0.30 + 0.70 * top) * mix(0.55, 0.15, age);
		albedo *= mix(vec3(1.0), vec3(0.50, 0.49, 0.44), streak);
		// Pumps, kerbs and posts get wiped now and then; walls do not. Paint
		// comes off walls only, down to the cement.
		low *= kind == 8 ? 1.0 : 0.5;
		float flake = texture(surface_noise, dirt * 3.1 + random * 3.0).g * 0.6 + grime * 0.4;
		float bare = smoothstep(0.80, 0.83, flake + 0.10 * low - 0.10 * age);
		albedo = mix(albedo, vec3(0.30, 0.285, 0.26) * color.g / 0.62, bare * (layer == 3.0 && kind == 8 ? 0.8 : 0.0));
		albedo = mix(albedo, vec3(0.115, 0.078, 0.048), low * 0.55);
		float damp = smoothstep(0.55, 0.0, place.y - 0.3 - (run - 0.5) * 1.2);
		albedo = mix(albedo, vec3(0.050, 0.062, 0.028), damp * smoothstep(0.35, 0.75, run) * 0.55 * (1.0 - 0.6 * age));
	}
	if (kind != 1 && kind < 9) {
		albedo *= 1.0 - 0.20 * smoothstep(0.55, 0.95, grime);
	}
	vec2 slope = (detail.rg * 2.0 - 1.0);
	float roughness = roof ? max(detail.b, 0.62) : detail.b;
	float specular = roof ? 0.22 : 0.4;
	if (kind == 1) {
		if (layer == 2.0) {
			float old = texture(surface_noise, UV * vec2(0.9, 0.12) + random).g;
			albedo = COLOR.rgb * COLOR.rgb * (0.55 + color.g);
			albedo = mix(albedo, vec3(0.17, 0.080, 0.042), smoothstep(0.72, 0.95, old) * 0.8);
			roughness = 0.5;
		} else {
			albedo = COLOR.rgb * COLOR.rgb * (0.90 + 0.14 * grime);
			slope *= 0.15;
			roughness = 0.38;
		}
	} else if (kind == 3) {
		slope *= 0.4;
		roughness = 0.5;
	} else if (kind == 4) {
		// Tiles of 20 cm with grout between them.
		vec2 p = side.y > 0.6 ? place.xz : (side.x > 0.6 ? place.zy : place.xy);
		vec2 cell = p / 0.20;
		vec2 pixel = max(fwidth(cell), vec2(0.03));
		vec2 line = smoothstep(vec2(0.0), pixel, abs(fract(cell + 0.5) - 0.5) - 0.006);
		float grout = 1.0 - line.x * line.y;
		vec2 id = floor(cell);
		float shade = fract(sin(dot(id, vec2(12.99, 78.23))) * 43758.5);
		albedo = COLOR.rgb * COLOR.rgb * (0.90 + 0.10 * shade) * (1.0 - 0.25 * grime);
		albedo = mix(albedo, vec3(0.30, 0.29, 0.27), grout * 0.7 / (1.0 + 6.0 * max(pixel.x, pixel.y)));
		slope = (vec2(shade, fract(shade * 7.3)) - 0.5) * 0.012;
		roughness = mix(0.12, 0.8, grout);
	} else if (kind == 5) {
		// Slats of 9 cm that roll up; each shop has its own paint.
		float slat = fract(place.y / 0.09);
		vec3 paint[4] = vec3[](vec3(0.46, 0.47, 0.48), vec3(0.20, 0.30, 0.42), vec3(0.42, 0.43, 0.42), vec3(0.22, 0.36, 0.30));
		albedo = paint[int(fract(random * 11.3) * 3.99)] * (0.75 + 0.35 * color.g) * mix(0.35, 1.0, smoothstep(0.0, 0.16, slat));
		float rub = texture(surface_noise, vec2(across * 0.4, place.y * 0.10) + random).g;
		albedo = mix(albedo, vec3(0.17, 0.085, 0.045), smoothstep(0.70, 0.95, rub + 0.35 * low) * 0.7);
		slope = vec2(0.0, (0.5 - slat) * 1.1) / (1.0 + 30.0 * fwidth(place.y));
		roughness = 0.48;
		specular = 0.5;
	} else if (kind == 6) {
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
		specular = 0.1;
	} else if (kind == 7) {
		// Poured concrete or paving bricks, with earth trodden over it.
		if (fract(random * 9.1) > 0.55) {
			vec2 cell = place.xz / vec2(0.21, 0.105);
			cell.x += 0.5 * mod(floor(cell.y), 2.0);
			vec2 pixel = max(fwidth(cell), vec2(0.04));
			vec2 line = smoothstep(vec2(0.0), pixel, abs(fract(cell + 0.5) - 0.5) - 0.05);
			float shade = fract(sin(dot(floor(cell), vec2(12.99, 78.23))) * 43758.5);
			albedo = color.rgb * mix(vec3(0.85, 0.80, 0.74), vec3(0.78, 0.56, 0.46), step(0.8, fract(random * 5.7))) * (0.75 + 0.35 * shade);
			albedo *= mix(0.45, 1.0, line.x * line.y);
		}
		vec4 mud = texture(surface_noise, place.xz / 5.0 + random * 3.0);
		albedo = mix(albedo, vec3(0.13, 0.090, 0.055), smoothstep(0.45, 0.85, mud.r * 0.6 + mud.g * 0.4) * 0.7);
	} else if (kind == 9) {
		albedo = COLOR.rgb * COLOR.rgb * (0.85 + 0.2 * grime);
		BACKLIGHT = albedo * 0.6;
		slope *= 0.2;
		roughness = 0.95;
		specular = 0.15;
	} else if (kind == 10) {
		albedo = COLOR.rgb * COLOR.rgb * 0.8;
		BACKLIGHT = albedo * vec3(0.6, 0.7, 0.3);
		slope = vec2(0.0);
		roughness = 0.5;
		specular = 0.3;
	}
	if (kind != 2 && kind != 4 && kind != 6) {
		apply_water(albedo, roughness, slope, 0.6, 0.0);
	}
	NORMAL = normalize(NORMAL + vec3(slope * 0.7, 0.0));
	// Sky light that reaches this place, baked by make_buildings.py.
	// What is missing came off sunlit ground and walls, which is warmer.
	AO = detail.a * COLOR.a;
	albedo *= mix(vec3(1.14, 1.0, 0.82), vec3(1.0), COLOR.a);
	if (kind == 12) {
		albedo = vec3(0.8);
		EMISSION = COLOR.rgb * mix(0.35, 3.2, night);
	} else if (kind == 14) {
		albedo = vec3(0.75);
		EMISSION = COLOR.rgb * COLOR.rgb * 7.0 * night;
	} else if (kind == 16) {
		// Curtains behind the pane, drawn to the sides or closed.
		float cloth = texture(surface_noise, vec2(across * 2.1, 0.3) + random).r;
		float drawn = step(0.42, fract(random * 9.7 + floor(across * 0.55) * 0.37 + side.x * 0.31));
		vec3 fabric = mix(vec3(0.30, 0.27, 0.21), wall_color(fract(random * 3.3)) * 0.30, 0.5) * (0.35 + 0.9 * cloth);
		albedo = mix(vec3(0.012, 0.016, 0.018), fabric * 0.55, drawn);
		roughness = 0.07;
		specular = 0.6;
		slope = vec2(0.0);
		AO = 1.0;
		// Most homes have a light on in the evening.
		float lit = step(0.35, fract(random * 9.7 + dot(floor(place.xz * 0.6), vec2(0.37, 0.71))));
		EMISSION = vec3(1.0, 0.66, 0.32) * lit * night * mix(0.30, 0.55, drawn) * (0.45 + 0.9 * cloth);
	}
	ALBEDO = albedo;
	ROUGHNESS = roughness;
	SPECULAR = specular;
}
