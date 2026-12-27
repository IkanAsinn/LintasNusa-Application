// Asphalt with wear, repairs and painted lines; also concrete and the verge.
// UV is metres right of the centre line and metres along the road. UV2.x is half
// the width of all lanes; UV2.y is 1 inside a junction, where lines stop. CUSTOM0 holds
// the metres past the nearest stop line, 1 where the centre line is solid for
// drivers with and against the stations, and which of them stop (1, -1, or 0
// for no stop line). CUSTOM1.x is the metres to the end of the pavement, past a
// hard shoulder if there is one, and negative beyond it. The vertex colour holds the
// weights of asphalt, concrete and gravel, and in alpha the lanes: count / 32,
// plus a half on one-way roads, or 0 for a road without lines. On the shoulder
// alpha falls from 1 at the pavement to a half at the outer edge.
shader_type spatial;

#include "surface.gdshaderinc"
#include "paving.gdshaderinc"

uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray ground_color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray ground_detail_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float line_width = 0.12;
uniform float edge_inset = 0.22;
uniform float dash_length = 3.0;
uniform float dash_period = 8.0;
uniform vec3 paint : source_color = vec3(0.80, 0.80, 0.76);

const float SMOOTH_ASPHALT = 0.0;
const float CRACKED_ASPHALT = 1.0;
const float GRAVEL = 2.0;
const float CONCRETE = 3.0;
const float EARTH = 5.0;

varying vec3 place;
varying vec3 up;
varying vec4 rules;
varying float margin;

void vertex() {
	rules = CUSTOM0;
	margin = CUSTOM1.x;
	place = VERTEX;
	up = NORMAL;
}

// Share of a pixel covered by a band, so thin lines do not flicker far away.
float band(float x, float center, float width, float pixel) {
	float low = max(x - pixel * 0.5, center - width * 0.5);
	float high = min(x + pixel * 0.5, center + width * 0.5);
	return clamp((high - low) / pixel, 0.0, 1.0);
}

// Lines on asphalt or concrete, from the same values as described at the top:
// `half` is half the width of the lanes, `code` the alpha of the vertex colour.
float painted_lines(vec2 at, vec2 shape, float code, vec4 limits) {
	int lanes = int(code * 32.0 + 0.5) % 16;
	bool one_way = code > 0.49;
	float half_width = shape.x;
	float across = abs(at.x);
	vec2 pixel = max(fwidth(at), vec2(0.001));
	float along = mod(at.y, dash_period);
	float dash = mix(
		band(along, dash_length * 0.5, dash_length, pixel.y),
		dash_length / dash_period,
		smoothstep(0.3, 0.9, pixel.y / dash_period));
	float lines = 0.0;
	if (lanes > 0) {
		// Lines between lanes. Four or more lanes in two directions are
		// split by a solid double line.
		float lane_width = 2.0 * half_width / float(lanes);
		float boundary = floor((at.x + half_width) / lane_width + 0.5);
		bool inside = boundary > 0.5 && boundary < float(lanes) - 0.5;
		bool middle = !one_way && lanes >= 4 && lanes % 2 == 0 && abs(boundary * 2.0 - float(lanes)) < 0.5;
		float x = at.x + half_width - boundary * lane_width;
		if (middle) {
			lines = band(abs(x), 0.14, line_width, pixel.x);
		} else if (inside && lanes == 2 && !one_way) {
			// Solid on the side of the drivers who may not overtake.
			vec2 solid = step(0.5, limits.yz);
			if (abs(solid.x - solid.y) > 0.5) {
				lines = max(
					band(x, -0.11, line_width, pixel.x) * max(dash, solid.x),
					band(x, 0.11, line_width, pixel.x) * max(dash, solid.y));
			} else {
				lines = band(x, 0.0, line_width, pixel.x) * max(dash, solid.x);
			}
		} else if (inside) {
			lines = band(x, 0.0, line_width, pixel.x) * dash;
		}
		float side = band(across, half_width - edge_inset, line_width, pixel.x);
		// No edge line where another road runs into this one.
		side *= one_way ? 1.0 - (at.x < 0.0 ? limits.y : limits.z) : 1.0;
		lines = max(lines, side) * step(shape.y, 0.99);
	}
	if (abs(limits.w) > 0.5) {
		// A line to stop at on their half, and behind it a crossing.
		float own = step(0.0, -at.x * limits.w) * step(0.12, across) * step(across, half_width - 0.30);
		lines = max(lines, band(limits.x, -0.25, 0.30, pixel.y) * own);
		float stripe = abs(fract(at.x / 0.8 + 0.25) - 0.5) * 0.8;
		float stripes = clamp((stripe - 0.2) / max(pixel.x, 0.004) + 0.5, 0.0, 1.0);
		stripes = mix(stripes, 0.5, smoothstep(0.25, 0.6, pixel.x));
		lines = max(lines, band(limits.x, 1.65, 2.1, pixel.y) * stripes * step(across, half_width - 0.15));
	}
	return lines;
}

void fragment() {
	// Asphalt and verge lie on the ground: their shadow would only show as a
	// dark crack where the verge ends. Bridges are concrete.
	if (IN_SHADOW_PASS && COLOR.g < 0.5) {
		discard;
	}
	vec3 n = normalize(up);
	vec2 metres = vec2(place.x, -place.z);
	vec2 dx = dFdx(metres);
	vec2 dy = dFdy(metres);
	vec4 big = texture(surface_noise, metres / 128.0);
	vec4 small = texture(surface_noise, metres / 16.0);
	float thin = 0.0;
	if (COLOR.r < 0.5 && COLOR.g < 0.5 && COLOR.a > 0.49) {
		// The shoulder dips into the ground. Where it is nearly there it ends in
		// patches, not along a ruler.
		float above = 0.22 * (COLOR.a * 2.0 - 1.0) - 0.10;
		above -= 0.075 * texture(surface_noise, metres / 5.0).g * smoothstep(0.2, 0.8, small.g + 0.3);
		if (above < 0.012 * fract(52.9829189 * fract(dot(FRAGCOORD.xy, vec2(0.06711056, 0.00583715))))) {
			discard;
		}
		thin = smoothstep(0.075, 0.010, above);
	}
	vec4 along_noise = texture(surface_noise, vec2(UV.x / 24.0, UV.y / 256.0));

	vec3 albedo;
	vec2 slope;
	float roughness;
	float occlusion;
	float height;
	float pool = 0.0;
	float shine = 0.5;
	float is_asphalt = COLOR.r;
	float across = abs(UV.x);

	if (is_asphalt > 0.5) {
		// Old and new stretches, and cracks mostly towards the edges.
		float age = smoothstep(0.35, 0.75, big.r * 0.7 + across / max(UV2.x, 1.0) * 0.3);
		float cracked = smoothstep(0.35, 0.65, age * 0.8 + (small.r - 0.5) * 0.6);
		Layer smooth_part = read_layer(color_map, detail_map, SMOOTH_ASPHALT, metres, 256.0, dx, dy);
		Layer old_part = read_layer(color_map, detail_map, CRACKED_ASPHALT, metres, 160.0, dx, dy);
		albedo = mix(smooth_part.albedo, old_part.albedo, cracked);
		slope = mix(smooth_part.slope, old_part.slope, cracked);
		roughness = mix(smooth_part.roughness, old_part.roughness, cracked);
		occlusion = mix(smooth_part.occlusion, old_part.occlusion, cracked);
		height = mix(smooth_part.height, old_part.height, cracked);
		albedo *= 0.85 + 0.35 * big.g;

		// Polished wheel tracks with a dark oily strip between them. Nobody
		// drives on the hard shoulder: it stays dull and gathers dust.
		int lanes = int(COLOR.a * 32.0 + 0.5) % 16;
		float driven = UV2.x > 0.0 ? 1.0 - smoothstep(UV2.x - 0.05, UV2.x + 0.05, across) : 0.0;
		float lane_width = lanes > 0 ? 2.0 * UV2.x / float(lanes) : (UV2.x < 2.4 ? 2.0 * UV2.x : UV2.x);
		float in_lane = (fract((UV.x + UV2.x) / max(lane_width, 0.1)) - 0.5) * lane_width;
		float tracks = smoothstep(0.42, 0.10, abs(abs(in_lane) - 0.78)) * driven;
		float oil = smoothstep(0.45, 0.0, abs(in_lane)) * (0.4 + 0.6 * along_noise.g) * driven;
		float shoulder = (1.0 - driven) * step(0.01, UV2.x);
		albedo = mix(albedo, albedo * 1.16 + vec3(0.012, 0.010, 0.006), shoulder * (0.7 + 0.3 * big.b));
		albedo *= 1.0 + 0.10 * tracks - 0.16 * oil;
		roughness -= 0.10 * tracks + 0.12 * oil;

		// Rectangular repairs in fresher asphalt with a tar seam.
		vec2 patch_cell = vec2(floor(UV.y / 23.0), sign(UV.x));
		vec3 r = fract(sin(vec3(dot(patch_cell, vec2(12.99, 78.23)), dot(patch_cell, vec2(39.35, 11.14)), dot(patch_cell, vec2(73.16, 52.24)))) * 43758.5453);
		if (r.x > 0.72 && UV2.y < 0.5) {
			vec2 half_size = vec2(min(0.5 + r.y * 0.9, UV2.x * 0.4), 1.0 + r.z * 5.0);
			vec2 center = vec2(patch_cell.y * UV2.x * 0.5, (patch_cell.x + 0.5) * 23.0);
			vec2 inside = half_size - abs(UV - center) + (small.rg - 0.5) * 0.10;
			float edge = min(inside.x, inside.y);
			float is_patch = smoothstep(-0.02, 0.02, edge);
			albedo = mix(albedo, smooth_part.albedo * vec3(0.62, 0.62, 0.64), is_patch * 0.85);
			float seam = smoothstep(0.05, 0.02, abs(edge));
			albedo = mix(albedo, vec3(0.012), seam * 0.8);
			roughness = mix(roughness, 0.45, seam * 0.8);
		}

		// Dust and soil creep in from the edge.
		float dust = smoothstep(0.75, -0.05, margin - (small.g - 0.5) * 0.9);
		dust = max(dust, smoothstep(0.0, 0.5, small.g - 0.62) * 0.35) * (0.45 + 0.55 * big.b);

		float lines = painted_lines(UV, UV2, COLOR.a, rules);
		// Paint wears off the high stones first and in the wheel tracks.
		float worn = smoothstep(0.55, 1.0, height * 0.45 + small.r * 0.45 + big.b * 0.35);
		lines *= 1.0 - worn * 0.85;
		albedo = mix(albedo, paint * (0.72 + 0.28 * small.g), lines);
		roughness = mix(roughness, 0.55, lines);
		slope *= 1.0 - 0.5 * lines;

		vec3 soil = vec3(0.20, 0.145, 0.095);
		albedo = mix(albedo, soil, dust * 0.5);
		roughness = mix(roughness, 0.95, dust * 0.6);
		// The very edge crumbles and lies under loose earth.
		float crumbs = texture(surface_noise, metres / 8.0).g * 0.6 + texture(surface_noise, metres / 2.0).r * 0.4;
		float spill = smoothstep(0.06, -0.03, margin - (crumbs - 0.5) * 0.45);
		albedo = mix(albedo, soil * (0.35 + 0.8 * height), spill * 0.85);
		roughness = mix(roughness, 0.95, spill);

		// Water collects in the wheel tracks and hollows.
		float hollow = big.b * 0.35 + small.r * 0.35 + tracks * 0.22 + (1.0 - height) * 0.18;
		pool = smoothstep(0.5, 1.0, wetness) * smoothstep(0.58, 0.72, hollow);
	} else if (COLOR.g > 0.5) {
		// Railings and decks: project along the flattest axis.
		vec3 a = abs(n);
		vec2 face = a.y > 0.6 ? metres : (a.x > a.z ? vec2(place.z, place.y) : vec2(place.x, place.y));
		Layer l = read_layer(color_map, detail_map, CONCRETE, face, 200.0, dFdx(face), dFdy(face));
		albedo = l.albedo * (0.75 + 0.4 * big.r);
		// Streaks of dirt and algae running down.
		float streak = texture(surface_noise, vec2((place.x + place.z) / 8.0, place.y / 64.0)).r;
		albedo *= mix(vec3(1.0), vec3(0.50, 0.52, 0.44), smoothstep(0.5, 0.95, streak) * (1.0 - a.y));
		slope = a.y > 0.6 ? l.slope : vec2(0.0);
		roughness = l.roughness;
		occlusion = l.occlusion;
		height = l.height;
		if (a.y > 0.6) {
			// Weathered cement: greyer, with tyre dirt, oil drips and the
			// joints between cast slabs.
			float grey = dot(albedo, vec3(0.3, 0.55, 0.15));
			albedo = mix(albedo, vec3(grey) * vec3(1.02, 1.0, 0.95), 0.75);
			albedo *= 0.82 + 0.36 * texture(surface_noise, metres / 7.3).g;
			float drip = smoothstep(0.70, 0.82, small.r * 0.6 + big.g * 0.5);
			albedo *= 1.0 - 0.45 * drip;
			roughness -= 0.15 * drip;
			vec2 joint = abs(fract(metres / 4.0) - 0.5) * 4.0;
			vec2 wide = max(fwidth(metres), vec2(0.001));
			vec2 gap = clamp((0.012 + wide * 0.5 - (2.0 - joint)) / wide, 0.0, 1.0) * min(vec2(1.0), 0.024 / wide);
			float seam = max(gap.x, gap.y);
			albedo *= 1.0 - 0.65 * seam;
			pool = smoothstep(0.6, 1.0, wetness) * smoothstep(0.60, 0.75, big.b * 0.6 + small.r * 0.4);
			float lines = painted_lines(UV, UV2, COLOR.a, rules);
			lines *= 1.0 - 0.7 * smoothstep(0.55, 1.0, height * 0.45 + small.r * 0.45 + big.b * 0.35);
			albedo = mix(albedo, paint * (0.72 + 0.28 * small.g), lines);
			roughness = mix(roughness, 0.55, lines);
		}
	} else if (COLOR.b > 0.12 && COLOR.b < 0.4) {
		// Shoulder in a city, the same as the terrain beside it.
		Layer l = read_layer(color_map, detail_map, CONCRETE, metres, 200.0, dx, dy);
		vec4 far_big = texture(surface_noise, metres / 256.0);
		albedo = paving(metres, l.albedo, far_big, texture(surface_noise, metres / 32.0)) * (0.82 + 0.36 * far_big.g);
		slope = l.slope * 0.6;
		roughness = l.roughness;
		occlusion = l.occlusion;
		height = l.height;
	} else {
		// Verge: earth with loose stones near the pavement.
		float near = smoothstep(-0.7, 0.0, margin - (small.r - 0.5) * 0.7) * step(0.01, UV2.x);
		near = max(near, COLOR.b);
		Layer soil = read_layer(ground_color_map, ground_detail_map, EARTH, metres, 200.0, dx, dy);
		Layer stones = read_layer(color_map, detail_map, GRAVEL, metres, 256.0, dx, dy);
		float t = clamp(near * 0.8 + (stones.height - soil.height) * 0.4 * near, 0.0, 1.0);
		albedo = mix(soil.albedo * (0.75 + 0.4 * big.g), stones.albedo * vec3(1.22, 1.08, 0.90), t);
		// Weeds.
		vec3 weed = vec3(0.10, 0.14, 0.035);
		albedo = mix(albedo, weed * (0.6 + soil.height), smoothstep(0.52, 0.72, small.g) * (1.0 - near) * (1.0 - thin) * 0.85);
		// Where it ends it is the very soil the terrain draws there, so no
		// edge shows.
		vec4 far_big = texture(surface_noise, metres / 256.0);
		vec3 ground = soil.albedo * ground_tint(far_big, texture(surface_noise, metres / 32.0)) * (0.82 + 0.36 * far_big.g);
		ground = mix(vec3(dot(ground, vec3(0.3, 0.6, 0.1))), ground, 0.72);
		albedo = mix(albedo, ground, thin);
		t *= 1.0 - thin;
		slope = mix(soil.slope, stones.slope, t);
		roughness = mix(mix(soil.roughness, stones.roughness, t), max(soil.roughness, 0.92), thin);
		occlusion = mix(soil.occlusion, stones.occlusion, t);
		shine = mix(0.35, mix(0.08, 0.5, wetness), thin);
		height = soil.height;
	}

	apply_water(albedo, roughness, slope, 0.9, pool);
	slope += rain_rings(metres, TIME) * pool;
	slope *= mix(1.0, 0.3, smoothstep(20.0, 120.0, length(VERTEX)));
	vec3 bumped = normalize(n + vec3(slope.x, 0.0, -slope.y) * 0.8);
	NORMAL = normalize((VIEW_MATRIX * vec4(bumped, 0.0)).xyz);
	ALBEDO = albedo;
	ROUGHNESS = clamp(roughness, 0.04, 1.0);
	AO = occlusion;
	AO_LIGHT_AFFECT = 0.4;
	SPECULAR = shine;
}
