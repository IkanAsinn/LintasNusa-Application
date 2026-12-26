// Yard of the ferry terminal: asphalt, concrete, paving and what is painted on it.
// Made by tools/assets/make_port.py. UV.x = kind / 255; UV2.x = root of the baked
// light of the masts; COLOR.a = share of the sky that is seen.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float lamp_light = 1.0;

const int ASPHALT = 0;
const int CONCRETE = 1;
const int WHITE_LINE = 2;
const int YELLOW_LINE = 3;
const int QUAY = 4;
const int PAVING = 5;
const int GREEN_WAY = 6;

varying vec3 place;
varying vec3 facing;
varying flat int kind;

void vertex() {
	kind = int(round(UV.x * 255.0)) % 32;
	place = VERTEX;
	facing = NORMAL;
}

float line_at(float p, float wide) {
	float pixel = fwidth(p);
	float d = abs(fract(p + 0.5) - 0.5);
	return smoothstep(wide + pixel, wide, d) * min(1.0, 2.0 * wide / max(pixel, 0.0001));
}

void fragment() {
	vec3 n = normalize(facing);
	bool upright = abs(n.y) < 0.6;
	float along = abs(n.x) > abs(n.z) ? place.z : place.x;
	vec2 metres = upright ? vec2(along, place.y) : place.xz;
	vec2 dx = dFdx(metres);
	vec2 dy = dFdy(metres);
	vec4 big = texture(surface_noise, metres / 23.0);
	vec4 mid = texture(surface_noise, metres / 4.3 + 0.21);
	vec4 fine = texture(surface_noise, metres / 0.6);
	vec3 albedo;
	vec2 slope;
	float roughness;
	float occlusion;
	float porosity = 0.8;
	bool paint = kind == WHITE_LINE || kind == YELLOW_LINE || kind == GREEN_WAY;

	if (kind == CONCRETE || kind == QUAY || kind == PAVING || (paint && place.z < 6.0)) {
		Layer l = read_layer(color_map, detail_map, 3.0, metres, 200.0, dx, dy);
		albedo = l.albedo;
		slope = l.slope;
		roughness = l.roughness;
		occlusion = l.occlusion;
		if (kind == PAVING) {
			// Interlocking bricks of 20 by 10 cm.
			vec2 cell = metres / vec2(0.21, 0.105);
			cell.x += 0.5 * mod(floor(cell.y), 2.0);
			vec2 pixel = max(fwidth(cell), vec2(0.05));
			vec2 edge = smoothstep(vec2(0.0), pixel, abs(fract(cell + 0.5) - 0.5) - 0.045);
			float shade = fract(sin(dot(floor(cell), vec2(12.99, 78.23))) * 43758.5);
			// A darker band every four metres.
			float band = step(0.90, fract(metres.x / 4.0)) + step(0.90, fract(metres.y / 4.0));
			albedo *= mix(vec3(0.86, 0.80, 0.74), vec3(0.72, 0.42, 0.34), min(band, 1.0)) * (0.80 + 0.30 * shade);
			albedo *= mix(0.45, 1.0, mix(edge.x * edge.y, 0.86, smoothstep(0.25, 0.8, max(pixel.x, pixel.y))));
			albedo = mix(albedo, vec3(0.060, 0.068, 0.034), smoothstep(0.62, 0.85, mid.g * 0.5 + big.r * 0.5) * 0.45);
		} else {
			// Slabs with joints.
			vec2 slab = metres / (upright ? vec2(6.0, 2.75) : vec2(5.0, 6.0));
			float joint = max(line_at(slab.x, 0.003), upright ? line_at(slab.y + 0.18, 0.004) : 0.0);
			float shade = fract(sin(dot(floor(slab), vec2(12.99, 78.23))) * 43758.5);
			albedo *= (0.88 + 0.16 * shade) * (1.0 - 0.6 * joint);
		}
		if (kind == QUAY) {
			// Weed and barnacles up to the high water mark, rust from above.
			float tide = place.y + (mid.r - 0.5) * 0.7;
			vec3 weed = mix(vec3(0.030, 0.040, 0.016), vec3(0.105, 0.100, 0.085), smoothstep(0.55, 0.75, fine.r));
			albedo = mix(albedo, weed, smoothstep(0.85, 0.25, tide));
			float run = texture(surface_noise, vec2(along * 0.42, place.y * 0.05)).g;
			albedo *= mix(vec3(1.0), vec3(0.48, 0.42, 0.34), smoothstep(0.45, 0.85, run) * 0.75);
			roughness = mix(roughness, 0.45, smoothstep(0.6, 0.1, tide));
		}
	} else {
		Layer new_part = read_layer(color_map, detail_map, 0.0, metres, 256.0, dx, dy);
		Layer old_part = read_layer(color_map, detail_map, 1.0, metres, 160.0, dx, dy);
		float t = smoothstep(0.40, 0.62, big.r * 0.7 + mid.g * 0.3);
		albedo = mix(new_part.albedo, old_part.albedo, t);
		slope = mix(new_part.slope, old_part.slope, t);
		roughness = mix(new_part.roughness, old_part.roughness, t);
		occlusion = mix(new_part.occlusion, old_part.occlusion, t);
		// Patches of repairs with a tar seam, and the grey of dust.
		vec2 cell = metres / vec2(9.0, 13.0);
		vec2 id = floor(cell);
		vec2 r = fract(sin(vec2(dot(id, vec2(127.1, 311.7)), dot(id, vec2(269.5, 183.3)))) * 43758.5453);
		vec2 away = abs((fract(cell) - 0.30 - 0.4 * r) * vec2(9.0, 13.0)) - vec2(0.9 + 1.2 * r.x, 1.2 + 1.8 * r.y);
		float edge = max(away.x, away.y);
		float mend = step(0.55, r.y) * smoothstep(0.02, -0.02, edge);
		albedo *= 1.0 - 0.34 * mend;
		albedo *= 1.0 - 0.5 * step(0.55, r.y) * smoothstep(0.05, 0.02, abs(edge));
		albedo *= 0.80 + 0.35 * big.g;
		albedo = mix(albedo, vec3(dot(albedo, vec3(0.33))), 0.45);
	}
	if (!upright && kind != PAVING) {
		// Where vehicles wait: oil in the middle of the lanes, rubber from tyres.
		float queue = step(-18.3, place.x) * step(place.x, -4.2) * smoothstep(29.0, 34.0, place.z) * smoothstep(99.0, 94.0, place.z);
		float lane = mod(place.x + 4.25, 3.5) - 1.75;
		float drip = smoothstep(0.62, 0.05, abs(lane)) * smoothstep(0.42, 0.72, mid.a * 0.6 + fine.r * 0.4);
		albedo *= 1.0 - 0.50 * queue * drip;
		roughness = mix(roughness, 0.45, 0.5 * queue * drip);
		float tyre = smoothstep(0.30, 0.05, abs(abs(lane) - 0.80));
		albedo *= 1.0 - 0.16 * queue * tyre;
		float exit_way = smoothstep(4.6, 6.0, place.x) * smoothstep(13.4, 12.0, place.x) * smoothstep(18.0, 24.0, place.z) * smoothstep(128.0, 120.0, place.z);
		albedo *= 1.0 - 0.16 * exit_way * smoothstep(0.45, 0.10, abs(abs(place.x - 9.0) - 0.85));
		albedo *= 1.0 - 0.30 * smoothstep(0.62, 0.95, mid.b * 0.5 + fine.g * 0.2 + big.a * 0.3);
	}
	if (paint) {
		vec3 colors[3] = vec3[](vec3(0.66, 0.66, 0.63), vec3(0.66, 0.42, 0.035), vec3(0.030, 0.20, 0.095));
		vec3 color = colors[kind == GREEN_WAY ? 2 : kind - 2];
		float worn = smoothstep(0.50, 0.74, fine.r * 0.35 + mid.g * 0.45 + big.r * 0.28);
		albedo = mix(color * (0.78 + 0.25 * mid.r) * mix(0.75, 1.0, occlusion), albedo, worn * 0.85);
		roughness = mix(0.60, roughness, worn);
		slope *= mix(0.45, 1.0, worn);
		porosity = 0.4;
	}

	float open = smoothstep(0.55, 0.80, COLOR.a);
	if (upright) {
		apply_water(albedo, roughness, slope, porosity, 0.0);
	} else {
		float low = big.r * 0.55 + mid.r * 0.35 + (1.0 - occlusion) * 0.2;
		float pool = smoothstep(0.52, 0.72, low + wetness * 0.35 - 0.16) * smoothstep(0.35, 0.8, wetness) * open;
		vec3 wet_albedo = albedo;
		float wet_roughness = roughness;
		apply_water(wet_albedo, wet_roughness, slope, porosity, pool);
		albedo = mix(albedo, wet_albedo, open);
		roughness = mix(roughness, wet_roughness, open);
		if (pool > 0.01) {
			slope += rain_rings(place.xz, TIME) * pool;
		}
	}
	vec3 a = upright ? normalize(cross(vec3(0.0, 1.0, 0.0), n)) : vec3(1.0, 0.0, 0.0);
	vec3 b = upright ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0);
	vec3 bent = normalize(n + (a * slope.x + b * slope.y) * 0.6);
	NORMAL = normalize((VIEW_MATRIX * MODEL_MATRIX * vec4(bent, 0.0)).xyz);
	ALBEDO = albedo;
	ROUGHNESS = roughness;
	SPECULAR = 0.4;
	AO = occlusion * COLOR.a;
	EMISSION = albedo * vec3(1.0, 0.93, 0.80) * UV2.x * UV2.x * lamp_light * smoothstep(0.1, 0.6, night);
}
