// Ferry and terminal: painted steel and everything that stands on it. Made by
// tools/assets/shipkit.py.
//   UV.x   = (kind + 32 * room) / 255, UV.y = a free value: rust, strength
//   UV2.x  = root of the light of the lamps around, baked
//   COLOR  = root of the albedo; alpha = share of the sky that is seen
// Rooms: 0 open air, 1 car deck, 2 saloon, 3 bridge.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
global uniform float wind;
// Strength of the baked lamps, 0 to switch them off.
uniform float lamp_light = 1.0;

const int HULL = 0;
const int PAINT = 1;
const int DECK = 2;
const int ZINC = 3;
const int RUBBER = 4;
const int LAMP = 5;
const int VINYL = 6;
const int WOOD = 7;
const int GELCOAT = 8;
const int ANTIFOUL = 9;
const int FLOOR = 10;
const int HAZARD = 11;
const int MARKING = 12;
const int CLOTH = 13;
const int SHEET = 14;
const int WALL = 15;
const int TILE = 16;
const int PANEL = 17;
const int BULB = 18;
const int ROPE = 19;

const vec3 RUST = vec3(0.150, 0.056, 0.022);
const vec3 LAMP_TINT = vec3(1.0, 0.93, 0.80);

varying vec3 place;
varying vec3 facing;
varying flat int kind;
varying flat int room;

void vertex() {
	int code = int(round(UV.x * 255.0));
	kind = code % 32;
	room = code / 32;
	place = VERTEX;
	facing = NORMAL;
	if (kind == CLOTH && room == 0) {
		// A flag: more swing the further from its mast.
		VERTEX.x += sin(TIME * 5.0 - UV.y * 6.0 + VERTEX.y) * UV.y * (0.05 + 0.18 * wind);
	}
}

// A line at whole numbers of p, `wide` in units of p; fades instead of flickering.
float line_at(float p, float wide) {
	float pixel = fwidth(p);
	float d = abs(fract(p + 0.5) - 0.5);
	return smoothstep(wide + pixel, wide, d) * min(1.0, 2.0 * wide / max(pixel, 0.0001));
}

void fragment() {
	vec3 n = normalize(facing);
	bool upright = abs(n.y) < 0.6;
	float along = abs(n.x) > abs(n.z) ? place.z : place.x;
	vec2 wall = vec2(along, place.y);
	vec2 metres = upright ? wall : place.xz;
	vec4 big = texture(surface_noise, metres / 13.0);
	vec4 mid = texture(surface_noise, metres / 2.7 + 0.37);
	vec4 fine = texture(surface_noise, metres / 0.45);
	vec3 paint = COLOR.rgb * COLOR.rgb;
	float value = UV.y;
	vec3 albedo = paint;
	vec2 slope = vec2(0.0);
	float roughness = 0.5;
	float metallic = 0.0;
	float specular = 0.5;
	float coat = 0.0;
	float porosity = 0.15;
	vec3 emission = vec3(0.0);

	if (kind == HULL || kind == PAINT) {
		// Rolled on by hand, layer over layer.
		albedo *= 0.90 + 0.10 * mid.r + 0.10 * big.r;
		roughness = 0.40 + 0.18 * mid.g;
		slope = (fine.rg - 0.5) * 0.035;
		float drip = texture(surface_noise, vec2(along * 0.85, place.y * 0.045)).g;
		float thin = texture(surface_noise, vec2(along * 3.1, place.y * 0.09) + 0.5).r;
		float streak = 0.0;
		float seam = 0.0;
		float below = 0.4;
		if (kind == HULL && upright) {
			// Plates of 6 by 1.9 m with welds, dished between the frames.
			vec2 plate = vec2(along / 6.0, place.y / 1.9);
			plate.x += 0.5 * mod(floor(plate.y), 2.0);
			float weld = max(line_at(plate.x, 0.0020), line_at(plate.y, 0.0063));
			vec2 off = abs(fract(plate + 0.5) - 0.5) * vec2(6.0, 1.9);
			seam = smoothstep(0.09, 0.02, min(off.x, off.y));
			below = smoothstep(0.30, 1.0, fract(plate.y));
			float shade = fract(sin(dot(floor(plate), vec2(12.99, 78.23))) * 43758.5);
			albedo *= (0.96 + 0.07 * shade) * (1.0 - 0.22 * weld);
			slope.x += sin(along * 6.2832 / 0.75) * 0.016 * (0.4 + big.g);
			slope.y += sin(place.y * 6.2832 / 0.95) * 0.008;
			// Rain carries dirt down the sides.
			streak = smoothstep(0.42, 0.80, drip * 0.7 + thin * 0.3);
			albedo *= mix(vec3(1.0), vec3(0.66, 0.64, 0.58), streak * 0.55 * (0.4 + value));
			// Spray dries to a pale film near the water.
			float salt = smoothstep(3.6, 0.3, place.y) * step(0.0, place.y) * smoothstep(0.25, 0.75, mid.b * 0.5 + big.b * 0.5);
			albedo = mix(albedo, vec3(0.50, 0.52, 0.50), salt * 0.30);
			roughness += 0.25 * salt;
		}
		// Rust breaks through where the value is high, and runs down.
		// Small chips along the welds, hardly any on the flat of a plate.
		float spot = texture(surface_noise, metres / 0.19 + 0.7).g;
		float place_for_it = smoothstep(0.50, 0.85, mid.g * 0.6 + big.a * 0.4 + 0.12 * value);
		float chip = smoothstep(0.96 - 0.09 * seam, 1.02 - 0.07 * seam, spot * 0.66 + fine.g * 0.24 + (room > 0 ? 0.10 : 0.12) * place_for_it + 0.07 * value);
		float run = upright ? smoothstep(0.92 - 0.42 * value, 1.05 - 0.30 * value, drip * 0.55 + thin * 0.55) * below : 0.0;
		float rust = clamp(chip * step(0.02, value) + run * value * 0.75, 0.0, 1.0);
		albedo = mix(albedo, RUST * (0.7 + 0.9 * fine.r), rust * (kind == HULL ? 0.75 : 0.65));
		roughness = mix(roughness, 0.9, rust);
		slope += (fine.ba - 0.5) * 0.25 * rust;
		if (room > 0) {
			albedo *= 0.94 + 0.08 * mid.b;
		}
	} else if (kind == DECK) {
		// Paint with sand in it, trodden and driven off to the primer.
		float grain = texture(surface_noise, metres / 0.11).r;
		float track = 0.0;
		if (room == 1) {
			float lane = abs(mod(place.x, 3.5) - 1.75);
			track = smoothstep(0.42, 0.10, abs(lane - 0.80)) * smoothstep(47.0, 40.0, abs(place.z) - 6.0);
		}
		float wear = smoothstep(0.50, 0.78, mid.r * 0.45 + big.g * 0.40 + fine.r * 0.20 + 0.16 * track + 0.10 * value);
		albedo *= 0.82 + 0.20 * big.r + 0.16 * (grain - 0.5);
		vec3 bare = mix(vec3(0.115, 0.105, 0.095), vec3(0.20, 0.195, 0.185), fine.g);
		albedo = mix(albedo, bare, wear * 0.55);
		albedo *= 1.0 - 0.42 * track * (0.55 + 0.6 * mid.g);
		// Oil, and rust along the welds of the plates.
		float oil = room == 1 ? smoothstep(0.70, 0.80, mid.a * 0.65 + big.b * 0.35) : 0.0;
		albedo *= 1.0 - 0.45 * oil;
		vec2 plate = place.xz / vec2(2.0, 6.0);
		float weld = max(line_at(plate.x, 0.005), line_at(plate.y, 0.0018));
		float rust = weld * smoothstep(0.35, 0.65, mid.b) + smoothstep(0.76, 0.84, fine.b * 0.45 + mid.g * 0.55) * 0.8;
		albedo = mix(albedo * (1.0 - 0.15 * weld), RUST * (0.8 + 0.6 * fine.r), clamp(rust, 0.0, 1.0) * 0.6);
		slope = (texture(surface_noise, metres / 0.11).rg - 0.5) * 0.22 * (1.0 - wear * 0.6);
		roughness = mix(0.72, 0.50, max(wear * 0.6, oil));
		specular = 0.4;
		porosity = 0.5;
	} else if (kind == ZINC) {
		albedo *= 0.72 + 0.35 * fine.b;
		metallic = 0.65;
		roughness = 0.40 + 0.20 * mid.r;
		float rust = smoothstep(0.98 - 0.30 * value, 1.10 - 0.25 * value, fine.g * 0.55 + mid.g * 0.55);
		albedo = mix(albedo, RUST * (0.7 + fine.r), rust);
		metallic *= 1.0 - rust;
		roughness = mix(roughness, 0.9, rust);
	} else if (kind == RUBBER) {
		albedo *= 0.8 + 0.5 * mid.r;
		roughness = 0.75;
		specular = 0.3;
	} else if (kind == LAMP) {
		albedo = paint * 0.75;
		// Below deck the lamps burn all day.
		emission = paint * value * (room == 0 ? mix(0.05, 2.6, night) : mix(3.0, 1.7, night));
		roughness = 0.3;
	} else if (kind == VINYL) {
		albedo *= 0.86 + 0.18 * mid.r;
		roughness = 0.42 + 0.12 * fine.r;
		slope = (fine.rg - 0.5) * 0.05;
	} else if (kind == WOOD) {
		vec2 grain = abs(n.y) > 0.6 ? place.xz : wall;
		float a = texture(surface_noise, grain * vec2(0.5, 9.0)).r;
		float b = texture(surface_noise, grain * vec2(9.0, 0.5)).r;
		albedo *= 0.55 + 0.75 * min(a, b) + 0.2 * mid.g;
		// Varnish that went grey.
		albedo = mix(albedo, vec3(0.24, 0.22, 0.19), smoothstep(0.45, 0.8, mid.b) * 0.5);
		roughness = 0.62;
		porosity = 0.6;
	} else if (kind == GELCOAT) {
		albedo *= 0.88 + 0.14 * big.r;
		albedo = mix(albedo, vec3(dot(albedo, vec3(0.4))) + 0.05, 0.14 * mid.g * max(n.y, 0.0));
		roughness = 0.28 + 0.15 * mid.g;
		coat = 0.35;
	} else if (kind == ANTIFOUL) {
		float weed = smoothstep(-0.9, 0.3, place.y + (mid.r - 0.5) * 0.7);
		albedo = mix(albedo * (0.7 + 0.5 * mid.g), vec3(0.030, 0.045, 0.018), weed * 0.7);
		roughness = 0.8;
		porosity = 0.0;
	} else if (kind == FLOOR) {
		vec2 tile = metres / 0.50;
		float joint = max(line_at(tile.x, 0.004), line_at(tile.y, 0.004));
		float shade = fract(sin(dot(floor(tile), vec2(12.99, 78.23))) * 43758.5);
		albedo *= (0.90 + 0.10 * shade + 0.16 * (texture(surface_noise, metres / 0.06).r - 0.5)) * (1.0 - 0.35 * joint);
		roughness = 0.30 + 0.25 * mid.r;
	} else if (kind == HAZARD) {
		float p = (upright ? along + place.y : place.x + place.z) / 0.42;
		float pixel = fwidth(p);
		float stripe = mix(smoothstep(0.25 - pixel, 0.25 + pixel, abs(fract(p) - 0.5)), 0.5, smoothstep(0.4, 1.0, pixel));
		albedo = mix(vec3(0.020), paint, stripe) * (0.85 + 0.2 * mid.r);
		float rub = smoothstep(0.62, 0.74, fine.g * 0.4 + mid.g * 0.5 + 0.12 * value);
		albedo = mix(albedo, RUST * 1.3, rub * 0.7);
		roughness = 0.5 + 0.3 * rub;
	} else if (kind == MARKING) {
		float worn = smoothstep(0.42, 0.66, fine.r * 0.40 + mid.g * 0.60 + 0.12 * value - 0.06);
		vec3 below = room == 1 ? vec3(0.11, 0.13, 0.125) : vec3(0.050, 0.11, 0.080);
		albedo = mix(albedo * (0.80 + 0.2 * big.r), below, worn * 0.75);
		roughness = 0.62;
		porosity = 0.3;
	} else if (kind == CLOTH) {
		albedo *= 0.9 + 0.2 * mid.r;
		BACKLIGHT = albedo * 0.5;
		roughness = 0.95;
		specular = 0.15;
	} else if (kind == SHEET) {
		// Corrugated roof; the waves run down the slope.
		float wave = (abs(n.x) > abs(n.z) ? place.z : place.x) / 0.076;
		float pixel = fwidth(wave);
		slope.x = cos(wave * 6.2832) * 0.45 * smoothstep(0.7, 0.2, pixel);
		float drip = texture(surface_noise, vec2(place.z * 0.6, place.x * 0.12)).g;
		albedo *= 0.80 + 0.25 * big.r;
		albedo = mix(albedo, RUST * 1.4, smoothstep(0.58, 0.88, drip * 0.7 + mid.g * 0.3) * (0.3 + value) * step(0.0, n.y));
		roughness = 0.5;
	} else if (kind == WALL) {
		// Plaster and poured concrete.
		float run = texture(surface_noise, vec2(along * 0.5, place.y * 0.06)).g;
		albedo *= 0.80 + 0.22 * mid.r + 0.10 * (fine.r - 0.5);
		if (upright) {
			albedo *= mix(vec3(1.0), vec3(0.55, 0.54, 0.48), smoothstep(0.45, 0.85, run * 0.7 + mid.g * 0.3) * (0.25 + 0.6 * value));
		}
		slope = (fine.rg - 0.5) * 0.14;
		roughness = 0.86;
		specular = 0.3;
		porosity = 0.7;
	} else if (kind == TILE) {
		vec2 tile = (upright ? wall : place.xz) / (upright ? 0.20 : 0.40);
		float joint = max(line_at(tile.x, 0.012), line_at(tile.y, 0.012));
		float shade = fract(sin(dot(floor(tile), vec2(12.99, 78.23))) * 43758.5);
		albedo *= (0.90 + 0.10 * shade) * (1.0 - 0.10 * mid.r);
		albedo = mix(albedo, vec3(0.24, 0.23, 0.21), joint * 0.6);
		roughness = mix(0.16, 0.8, joint);
	} else if (kind == PANEL) {
		albedo *= 0.94 + 0.08 * mid.r;
		roughness = 0.55;
		specular = 0.35;
	} else if (kind == BULB) {
		emission = paint * value * mix(0.25, 9.0, night);
		roughness = 0.2;
	} else if (kind == ROPE) {
		float twist = sin((place.x + place.y * 1.3 + place.z) * 180.0);
		albedo *= 0.85 + 0.12 * twist * smoothstep(0.03, 0.005, fwidth(place.y) + fwidth(place.x));
		roughness = 0.95;
		specular = 0.2;
	}

	// Rain stays outside and does not reach under a roof.
	float open = room == 0 ? smoothstep(0.58, 0.80, COLOR.a) : 0.0;
	if (open > 0.0 && kind != LAMP && kind != BULB) {
		vec3 wet_albedo = albedo;
		float wet_roughness = roughness;
		float pool = kind == DECK && !upright ? smoothstep(0.55, 0.75, mid.b * 0.5 + big.r * 0.5) * smoothstep(0.35, 0.8, wetness) : 0.0;
		apply_water(wet_albedo, wet_roughness, slope, porosity, pool);
		if (pool > 0.01) {
			slope += rain_rings(place.xz, TIME) * pool;
		}
		albedo = mix(albedo, wet_albedo, open);
		roughness = mix(roughness, wet_roughness, open);
	}

	vec3 a = upright ? normalize(cross(vec3(0.0, 1.0, 0.0), n)) : vec3(1.0, 0.0, 0.0);
	vec3 b = upright ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0);
	vec3 bent = normalize(n + a * slope.x + b * slope.y);
	NORMAL = normalize((VIEW_MATRIX * MODEL_MATRIX * vec4(bent, 0.0)).xyz);

	// The lamps were baked, so the whole ship is lit without real lights.
	float baked = UV2.x * UV2.x * lamp_light * (room == 0 ? 0.75 * smoothstep(0.1, 0.6, night) : mix(0.62, 0.32, night));
	emission += albedo * LAMP_TINT * baked;
	ALBEDO = albedo;
	ROUGHNESS = clamp(roughness, 0.03, 1.0);
	METALLIC = metallic;
	// No reflection of the sky deep inside.
	SPECULAR = specular * smoothstep(0.02, 0.35, COLOR.a);
	CLEARCOAT = coat;
	CLEARCOAT_ROUGHNESS = 0.12;
	AO = COLOR.a;
	EMISSION = emission;
}
