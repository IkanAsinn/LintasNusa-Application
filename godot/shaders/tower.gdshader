// Walls of towers, drawn from sums only: rows of windows that fit the size of
// each box. INSTANCE_CUSTOM: kind + 8 * role, dice, height of the foot above
// the ground, height of a storey. Roles: 0 podium, 1 shaft, 2 crown.
shader_type spatial;

#include "tower.gdshaderinc"

global uniform float night;
global uniform float day_hour;
global uniform float wetness;
global uniform sampler2D surface_noise : filter_linear_mipmap_anisotropic, repeat_enable;

varying flat vec4 info;
varying flat vec3 outward;
varying flat float wall;
varying flat float top;
varying vec2 place;

void vertex() {
	info = INSTANCE_CUSTOM;
	vec3 size = vec3(length(MODEL_MATRIX[0].xyz), length(MODEL_MATRIX[1].xyz), length(MODEL_MATRIX[2].xyz));
	int kind = int(info.x) % 8;
	int role = int(info.x) / 8;
	float thin = min(size.x, size.z);
	// Some towers of glass have their corners cut off.
	float cut = kind == 0 && role > 0 && fract(info.y * 7.3) > 0.55 ? thin * 0.16 : 0.0;
	VERTEX.xz += UV * cut / size.xz;
	outward = NORMAL;
	vec3 side = abs(NORMAL);
	wall = side.x > 0.9 ? size.z - 2.0 * cut : (side.z > 0.9 ? size.x - 2.0 * cut : cut * 1.4142);
	place = vec2(UV2.x * wall, info.z + VERTEX.y * size.y);
	top = info.z + size.y;
	if (NORMAL.y > 0.5) {
		place = VERTEX.xz * size.xz;
	}
	// The scale of a box would bend slanting normals.
	mat3 turn = mat3(MODEL_MATRIX[0].xyz / size.x, MODEL_MATRIX[1].xyz / size.y, MODEL_MATRIX[2].xyz / size.z);
	NORMAL = normalize(inverse(MODEL_NORMAL_MATRIX) * (turn * NORMAL));
}

// Share of a pixel of width `w` around x that lies between a and b of a cell.
float pulse(float x, float a, float b, float w) {
	vec2 e = vec2(x - 0.5 * w, x + 0.5 * w);
	vec2 sum = floor(e) * (b - a) + clamp(fract(e) - a, 0.0, b - a);
	return clamp((sum.y - sum.x) / w, 0.0, 1.0);
}

void fragment() {
	int kind = int(info.x) % 8;
	int role = int(info.x) / 8;
	float r = info.y;
	float storey = info.w;
	vec3 paint = pow(wall_paint(kind, r), vec3(1.5));
	float dark = smoothstep(0.15, 0.75, night);
	vec3 glow = vec3(0.0);
	float grime = texture(surface_noise, vec2(place.x / 23.0, place.y / 61.0) + r * 9.0).g;
	if (outward.y > 0.5) {
		ALBEDO = vec3(0.17, 0.165, 0.155) * (0.7 + 0.6 * texture(surface_noise, place / 19.0 + r).r);
		ROUGHNESS = 0.9;
		if (kind == 5) {
			// Sheets of metal, with some to let the light in.
			float rib = pulse(place.x / 0.9, 0.0, 0.25, max(fwidth(place.x / 0.9), 1e-4));
			vec2 sheet = floor(place / vec2(5.4, 3.0));
			float clear = step(0.93, dice(sheet + r * 91.0));
			ALBEDO = mix(vec3(0.30, 0.31, 0.32), paint * 0.8, step(0.5, fract(r * 3.3))) * (0.8 + 0.4 * grime) * (1.0 - 0.25 * rib);
			ALBEDO = mix(ALBEDO, vec3(0.48, 0.50, 0.48), clear);
			ROUGHNESS = 0.6;
		}
	} else {
		// Widths of a window and its frame, by kind.
		float bay = kind == 0 ? 1.7 : (kind == 1 ? 3.0 : (kind == 2 ? 3.6 : 3.8));
		vec4 pane = kind == 0 ? vec4(0.03, 0.97, 0.02, 0.98)
			: (kind == 1 ? vec4(0.10, 0.90, 0.26, 0.88)
			: (kind == 2 ? vec4(0.14, 0.86, 0.02, 0.76) : vec4(0.18, 0.82, 0.14, 0.82)));
		bool street = role == 0 && place.y < storey;
		if (role == 0 && !street) {
			bay = 4.2;
			pane = vec4(0.05, 0.95, 0.30, 0.86);
		} else if (street) {
			bay = 5.0;
			pane = vec4(0.05, 0.95, 0.03, 0.80);
		}
		if (kind == 4) {
			// Shop windows below, and few windows above.
			street = place.y < storey;
			bay = street ? 4.0 : 6.0;
			pane = street ? vec4(0.04, 0.96, 0.03, 0.70) : vec4(0.12, 0.88, 0.38, 0.74);
		} else if (kind == 5) {
			bay = 6.0;
			pane = vec4(0.10, 0.90, 0.72, 0.84);
			street = false;
		}
		float bays = max(round(wall / bay), 1.0);
		vec2 cell = vec2((place.x / max(wall, 0.01) + 0.5) * bays, place.y / storey);
		vec2 width = max(fwidth(cell), vec2(1e-4));
		float window = pulse(cell.x, pane.x, pane.y, width.x) * pulse(cell.y, pane.z, pane.w, width.y);
		window *= step(0.0, place.y) * (role == 2 ? 0.0 : 1.0);

		// Far away several windows share a pixel, and then one decision.
		vec2 group = exp2(ceil(log2(max(width * 1.4, vec2(1.0)))));
		vec2 id = floor(cell / group);
		float face = dot(outward.xz, vec2(3.0, 17.0)) + float(role) * 5.0;
		vec2 key = id + vec2(face * 31.0, r * 977.0);
		float chance = dice(key);
		float shade = dice(key + 71.7);
		float late = 1.0 - 0.55 * smoothstep(20.5, 24.0, day_hour) - 0.70 * (1.0 - smoothstep(4.0, 5.5, day_hour));
		float share;
		vec3 light;
		if (kind < 2) {
			// Whole floors of an office are lit or dark, some only in part.
			float floor_dice = dice(vec2(id.y, r * 613.0));
			share = floor_dice < 0.34 ? 0.90 : (floor_dice < 0.66 ? 0.35 : 0.05);
			share = mix(share, 0.43, clamp(log2(group.y) * 0.34, 0.0, 1.0));
			light = mix(vec3(0.62, 0.84, 1.0), vec3(1.0, 0.74, 0.42), step(0.62, fract(floor_dice * 9.1 + r)));
		} else {
			share = kind == 2 ? 0.42 : 0.50;
			light = mix(vec3(1.0, 0.50, 0.18), vec3(1.0, 0.76, 0.46), shade);
			if (kind == 2) {
				light = mix(light, vec3(0.60, 0.82, 1.0), step(0.78, fract(shade * 7.7)));
			}
		}
		share *= clamp(late, 0.1, 1.0);
		if (kind == 5) {
			light = vec3(0.80, 0.92, 1.0);
			share = 0.30 * late;
		} else if (kind == 4) {
			share = street ? 0.85 * clamp(late * 1.2, 0.15, 1.0) : 0.25 * late;
			light = mix(vec3(1.0, 0.86, 0.66), vec3(0.85, 0.93, 1.0), step(0.6, shade));
		}
		if (role == 0) {
			share = street ? 0.92 : share;
			light = mix(light, vec3(1.0, 0.68, 0.36), 0.6);
		}
		float blur = clamp(log2(max(group.x, group.y)) * 0.22, 0.0, 0.85);
		float lit = mix(step(chance, share), share, blur) * (0.45 + 0.9 * mix(shade * shade, 0.33, blur));
		// Ceiling lamps: the upper part of a window is brighter.
		float inside = mix(0.62 + 0.55 * fract(cell.y), 0.95, clamp(width.y * 1.5, 0.0, 1.0));
		// Furniture, blinds and people, when one is close.
		float near = 1.0 - clamp(width.x * 6.0, 0.0, 1.0);
		float things = texture(surface_noise, cell * vec2(0.21, 0.33) + shade).r;
		inside *= mix(1.0, 0.45 + 1.1 * things, near * 0.7);
		glow = light * lit * inside * window * dark * (street ? 0.42 : 0.36);

		vec3 body = paint * (0.72 + 0.5 * grime);
		if (kind == 5) {
			// Corrugated walls on a concrete foot, with some large doors.
			float rib = pulse(place.x / 0.45, 0.0, 0.5, max(fwidth(place.x / 0.45), 1e-4));
			body *= mix(1.0, 0.84, rib);
			body = mix(body, vec3(0.30, 0.29, 0.27) * (0.8 + 0.4 * grime), step(place.y, 1.1));
			float gate = step(0.72, dice(vec2(floor(cell.x), r * 517.0)));
			float door = gate * pulse(cell.x, 0.14, 0.86, width.x) * step(place.y, 4.6) * step(0.0, place.y);
			float slat = pulse(place.y / 0.22, 0.0, 0.7, max(fwidth(place.y / 0.22), 1e-4));
			body = mix(body, vec3(0.20, 0.25, 0.30) * (0.7 + 0.5 * slat), door);
		} else if (kind == 4) {
			// Panels in a few colours above the shop windows, dark at night but
			// for some that are lit. Nothing is written on them.
			float strip = pulse(cell.y, 0.74, 0.99, width.y) * step(0.0, place.y) * step(place.y, storey);
			vec2 board = vec2(floor(cell.x), r * 317.0);
			vec3 bright[6] = vec3[](vec3(0.70, 0.10, 0.08), vec3(0.08, 0.24, 0.55), vec3(0.85, 0.55, 0.08), vec3(0.10, 0.42, 0.22), vec3(0.75, 0.75, 0.72), vec3(0.50, 0.12, 0.35));
			vec3 sign = bright[int(dice(board) * 5.99)];
			strip *= pulse(cell.x, 0.03, 0.97, width.x);
			body = mix(body, sign * 0.8, strip);
			glow += sign * strip * dark * step(dice(board + 9.0), 0.75 * clamp(late * 1.2, 0.1, 1.0)) * 0.55;
			float line = pulse(place.y / storey, 0.0, 0.05, width.y);
			body *= 1.0 - 0.3 * line;
		}
		float damp = smoothstep(2.0, 0.0, place.y) * 0.4;
		body *= 1.0 - damp;
		vec3 tint[5] = vec3[](vec3(0.020, 0.045, 0.060), vec3(0.018, 0.050, 0.045), vec3(0.050, 0.040, 0.028), vec3(0.022, 0.026, 0.034), vec3(0.055, 0.075, 0.090));
		vec3 glass = tint[int(fract(r * 11.3) * 4.99)] * (0.75 + 0.5 * shade);
		if (kind == 0) {
			// Panes in front of the floors are not to look through.
			float slab = pulse(cell.y, 0.0, 0.24, width.y);
			glass = mix(glass, glass * 2.2 + 0.012, slab);
			glow *= 1.0 - slab;
		} else {
			glass *= 0.6;
		}
		ALBEDO = mix(body, glass, window);
		ROUGHNESS = mix(0.82, kind == 0 ? 0.07 : 0.12, window);
		SPECULAR = mix(0.35, 0.85, window);
		METALLIC = window * (kind == 0 ? 0.35 : 0.0);
		if (window > 0.5 && near > 0.0) {
			// No pane hangs quite straight.
			vec2 lean = (vec2(dice(key + 3.1), dice(key + 9.4)) - 0.5) * 0.018 * near;
			NORMAL = normalize(NORMAL + vec3(lean, 0.0));
		}
		// Some have lines of light around the top, in one colour each.
		float style = fract(r * 23.7);
		vec3 lines[5] = vec3[](vec3(0.75, 0.90, 1.0), vec3(1.0, 0.62, 0.22), vec3(0.20, 0.55, 1.0), vec3(0.95, 0.25, 0.60), vec3(0.25, 0.95, 0.70));
		vec3 line = lines[int(fract(r * 41.1) * 4.99)];
		if (role == 2) {
			float slats = pulse(place.y / 0.45, 0.0, 0.55, max(fwidth(place.y / 0.45), 1e-4));
			ALBEDO = paint * mix(0.35, 0.8, slats);
			ROUGHNESS = 0.7;
			SPECULAR = 0.3;
			float edge = smoothstep(1.0, 0.5, top - place.y);
			float wash = smoothstep(top - info.z, 0.0, place.y - info.z);
			glow = style < 0.45 ? line * edge * 1.3 : (style < 0.70 ? vec3(1.0, 0.72, 0.40) * wash * 0.30 : vec3(0.0));
			glow *= dark;
		} else if (role == 1 && style < 0.18 && kind == 0) {
			// Lines down the corners.
			float corner = smoothstep(0.7, 0.3, 0.5 * wall - abs(place.x));
			glow += line * corner * dark * 0.8;
		}
	}
	float wet = clamp(wetness * 1.4, 0.0, 1.0);
	ALBEDO *= 1.0 - 0.25 * wet * step(0.5, ROUGHNESS);
	ROUGHNESS *= 1.0 - 0.35 * wet;
	EMISSION = glow;
}
