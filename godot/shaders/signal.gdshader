// Traffic lights. UV2.x = kind of surface in eighths: 0 paint, 1 zinc, 2 black
// plastic, 3 lens, 4 countdown, 5 concrete. UV2.y = lamp in quarters: red,
// yellow, green, countdown. INSTANCE_CUSTOM.x is the lamp that is lit and .y the
// seconds to show, 0 for none; .z is random per pole.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;

varying vec3 place;
varying flat int kind;
varying flat int lamp;
varying flat vec4 state;

const vec3 LAMP_TINT[3] = vec3[](vec3(1.0, 0.030, 0.012), vec3(1.0, 0.42, 0.015), vec3(0.015, 1.0, 0.42));

void vertex() {
	place = VERTEX;
	kind = int(floor(UV2.x * 8.0));
	lamp = int(floor(UV2.y * 4.0));
	state = INSTANCE_CUSTOM;
}

// Lit segments of a digit: top, upper right, lower right, bottom, lower left,
// upper left, middle.
int segments(int digit) {
	int table[10] = int[](63, 6, 91, 79, 102, 109, 125, 7, 127, 111);
	return table[clamp(digit, 0, 9)];
}

float bar(vec2 p, vec2 a, vec2 b) {
	vec2 d = b - a;
	return length(p - a - d * clamp(dot(p - a, d) / dot(d, d), 0.0, 1.0));
}

// How much of a seven-segment digit covers a point; p.x from -0.5 to 0.5 and
// p.y from -1 to 1.
float seven(vec2 p, int digit, float pixel) {
	vec2 corner[6] = vec2[](vec2(-0.5, 1.0), vec2(0.5, 1.0), vec2(0.5, 0.0), vec2(0.5, -1.0), vec2(-0.5, -1.0), vec2(-0.5, 0.0));
	int from[7] = int[](0, 1, 2, 3, 4, 5, 5);
	int to[7] = int[](1, 2, 3, 4, 5, 0, 2);
	int lit = segments(digit);
	float cover = 0.0;
	for (int i = 0; i < 7; i++) {
		if ((lit >> i & 1) == 1) {
			vec2 a = corner[from[i]];
			vec2 b = corner[to[i]];
			vec2 gap = normalize(b - a) * 0.17;
			cover = max(cover, smoothstep(0.115 + pixel, 0.115 - pixel, bar(p, a + gap, b - gap)));
		}
	}
	return cover;
}

// Single diodes that melt into an even light from afar.
float diodes(vec2 p, float pixel) {
	vec2 cell = vec2(p.x + 0.5 * mod(floor(p.y), 2.0), p.y);
	float bulb = smoothstep(0.48, 0.12, length(fract(cell) - 0.5));
	return mix(0.25 + 1.65 * bulb, 1.0, smoothstep(0.25, 0.7, pixel));
}

void fragment() {
	vec2 uv = vec2(UV.x, 1.0 - UV.y);
	// Dust lies on top, dirt runs down.
	vec2 around = vec2(atan(place.x, place.z) * 0.3, place.y / 9.0);
	float dirt = texture(surface_noise, around + state.z).r;
	float fine = texture(surface_noise, place.xy * 1.3 + place.z + state.z).g;
	vec3 albedo = COLOR.rgb;
	float roughness = 0.5;
	float metallic = 0.0;
	float specular = 0.5;
	vec3 emission = vec3(0.0);
	int lit = int(round(state.x));
	// Lenses throw their light forward; from the side they look dim.
	float ahead = smoothstep(0.05, 0.75, dot(normalize(NORMAL), normalize(VIEW)));
	float strength = mix(2.6, 1.5, night) * (0.12 + 0.88 * ahead);
	if (kind == 0) {
		// Paint that faded and chipped down to the metal.
		float chip = smoothstep(0.70, 0.78, fine * 0.65 + dirt * 0.45);
		albedo = mix(albedo * (0.85 + 0.25 * dirt), vec3(0.23, 0.16, 0.11), chip * 0.8);
		roughness = mix(0.42, 0.8, chip);
	} else if (kind == 1) {
		// Crystals of hot-dip zinc, dull with age.
		float flakes = texture(surface_noise, vec2(atan(place.x, place.z) * 0.9, place.y * 1.7) + state.z).b;
		albedo *= 0.72 + 0.30 * flakes + 0.12 * (fine - 0.5);
		metallic = 0.55;
		roughness = 0.44 + 0.18 * dirt;
	} else if (kind == 2) {
		// Black plastic turns grey in the sun.
		float bleached = max((INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).y, 0.0);
		albedo = mix(albedo, vec3(0.085, 0.082, 0.078), 0.15 + 0.35 * dirt * bleached + 0.35 * bleached);
		roughness = 0.46 + 0.14 * fine;
	} else if (kind == 3) {
		vec3 tint = LAMP_TINT[clamp(lamp, 0, 2)];
		float r = length(uv);
		float pixel = max(length(fwidth(uv)) * 9.0, 0.001);
		float spot = diodes(uv * 9.0, pixel);
		// Smoked glass with rows of dark diodes behind it.
		albedo = mix(vec3(0.030), tint * 0.075 + 0.010, 0.8) * (0.55 + 0.45 * spot);
		roughness = 0.09 + 0.10 * dirt;
		specular = 0.6;
		if (lamp == lit) {
			albedo *= 0.3;
			emission = tint * strength * spot * smoothstep(1.0, 0.90, r) * mix(1.0, 0.72, r * r);
			// The middle is so bright that it loses some colour.
			emission += vec3(1.0) * strength * 0.035 * smoothstep(0.75, 0.0, r) * spot;
		}
	} else if (kind == 4) {
		albedo = vec3(0.010);
		roughness = 0.12;
		int number = int(round(state.y));
		vec2 p = uv * vec2(1.36, 1.0) * 1.32;
		p.x += p.y * -0.06;
		float pixel = max(length(fwidth(p)), 0.002);
		float tens = seven(p + vec2(0.80, 0.0), number / 10, pixel) * (number >= 10 ? 1.0 : 0.0);
		float ones = seven(p - vec2(0.80, 0.0), number % 10, pixel);
		float cover = number > 0 ? max(tens, ones) : 0.0;
		float spot = diodes(p * 9.0, pixel * 9.0);
		albedo += vec3(0.018) * spot;
		emission = LAMP_TINT[clamp(lit, 0, 2)] * strength * 0.85 * cover * spot;
	} else {
		albedo *= 0.65 + 0.5 * dirt;
		roughness = 0.9;
		specular = 0.3;
	}
	if (kind != 3 && kind != 4) {
		// Earth splashed up from the ground.
		float low = smoothstep(0.75, 0.05, place.y + (dirt - 0.5) * 0.7);
		albedo = mix(albedo, vec3(0.16, 0.105, 0.065), low * 0.55);
		metallic *= 1.0 - low;
		roughness = mix(roughness, 0.92, low * 0.7);
	}
	vec2 slope = vec2(0.0);
	apply_water(albedo, roughness, slope, kind == 5 ? 0.7 : 0.15, 0.0);
	ALBEDO = albedo;
	ROUGHNESS = roughness;
	METALLIC = metallic;
	SPECULAR = specular;
	AO = COLOR.a;
	EMISSION = emission;
}
