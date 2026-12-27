// Ground made of photographed materials, blended by the weights in the mesh.
shader_type spatial;

#include "surface.gdshaderinc"
#include "paving.gdshaderinc"

uniform sampler2DArray color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray detail_map : filter_linear_mipmap_anisotropic, repeat_enable;
// Of the roads: concrete.
uniform sampler2DArray paving_color_map : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray paving_detail_map : filter_linear_mipmap_anisotropic, repeat_enable;

const float GRASS = 0.0;
const float FARMLAND = 1.0;
const float FOREST = 2.0;
const float SAND = 3.0;
const float ROCK = 4.0;
const float EARTH = 5.0;
const float CONCRETE = 3.0;

varying float altitude;
varying vec3 place;
varying vec3 up;

void vertex() {
	altitude = (MODEL_MATRIX * vec4(VERTEX, 1.0)).y;
	place = VERTEX;
	up = NORMAL;
}

void add(inout vec4 color, inout vec4 surface, inout float total, float index, float weight, vec2 metres, float repeats, vec2 dx, vec2 dy) {
	if (weight < 0.02) {
		return;
	}
	Layer l = read_layer(color_map, detail_map, index, metres, repeats, dx, dy);
	float w = height_weight(weight, l.height);
	color += vec4(l.albedo, l.height) * w;
	surface += vec4(l.slope, l.roughness, l.occlusion) * w;
	total += w;
}

// Rice fields: plots split by low dikes, each at its own stage of growth.
vec3 rice_field(vec2 metres, vec3 photo, vec4 noise, vec2 dx, vec2 dy) {
	vec2 to_edge;
	vec3 base = rice_color(metres, noise, to_edge);
	float pixel = length(dx) + length(dy);
	float detail = dot(photo, vec3(0.33)) / 0.12;
	base *= mix(1.0, clamp(detail, 0.4, 1.8), 0.6);
	float dike = smoothstep(0.75 + pixel, 0.35, min(to_edge.x, to_edge.y) + (noise.g - 0.5) * 0.5);
	return mix(base, mix(photo * vec3(0.5, 0.62, 0.4), vec3(0.12, 0.085, 0.05), noise.r * 0.7), dike);
}

// Height of small, slow waves on a river.
float ripple(vec2 p) {
	return texture(surface_noise, p / 32.0 + TIME * vec2(0.014, 0.008)).r
		+ texture(surface_noise, p.yx / 16.0 - TIME * vec2(0.009, 0.021)).g * 0.6
		+ texture(surface_noise, p / 128.0 + TIME * vec2(-0.003, 0.004)).g * 1.6;
}

void fragment() {
	vec2 metres = UV;
	vec2 dx = dFdx(metres);
	vec2 dy = dFdy(metres);
	float distance = length(VERTEX);
	vec4 big = texture(surface_noise, metres / 256.0);
	vec4 small = texture(surface_noise, metres / 32.0);
	vec3 n = normalize(up);

	// Rough edges between land types instead of straight blends.
	float ragged = (small.r - 0.5) * 0.7;
	vec4 w = clamp(COLOR + (COLOR * (1.0 - COLOR)) * 4.0 * ragged, 0.0, 1.0);
	float earth = clamp(UV2.x + UV2.x * (1.0 - UV2.x) * 4.0 * ragged, 0.0, 1.0);
	float steep = smoothstep(0.80, 0.66, n.y + (small.g - 0.5) * 0.16);
	// Rivers and ponds lie in the mesh as the opposite of pavement.
	float shallows = smoothstep(0.30, 0.75, -UV2.y + (small.g - 0.5) * 0.12);
	float river = smoothstep(0.45, 0.55, -UV2.y + (small.g - 0.5) * 0.12);
	float beach = smoothstep(2.6, 1.2, altitude + (big.g - 0.5) * 1.6);
	// Plains far from the sea can be as low as a beach.
	beach *= smoothstep(0.0, 0.35, COLOR.b);
	w.b = max(w.b, beach);
	w.a = max(w.a, steep);
	w.rg *= 1.0 - max(beach, steep);
	float paved = smoothstep(0.42, 0.58, UV2.y + (small.g - 0.5) * 0.08) * (1.0 - max(beach, steep));
	w *= 1.0 - paved;
	earth *= 1.0 - paved;
	// Trodden, thin spots in the grass.
	float grass = clamp(1.0 - dot(w, vec4(1.0)) - earth - paved, 0.0, 1.0);
	// Mud along the water.
	float mud = smoothstep(0.05, 0.4, -UV2.y) * grass;
	earth += mud;
	grass -= mud;
	float bare = smoothstep(0.74, 0.92, small.g * 0.6 + big.r * 0.4) * grass * 0.7;
	earth += bare;
	grass -= bare;

	vec4 color = vec4(0.0);
	vec4 surface = vec4(0.0);
	float total = 0.0;
	add(color, surface, total, GRASS, grass, metres, 256.0, dx, dy);
	add(color, surface, total, FARMLAND, w.r, metres, 200.0, dx, dy);
	add(color, surface, total, FOREST, w.g, metres, 160.0, dx, dy);
	add(color, surface, total, SAND, w.b, metres, 64.0, dx, dy);
	add(color, surface, total, EARTH, earth, metres, 200.0, dx, dy);
	if (w.a > 0.02) {
		// Cliffs are seen from the side, so project along the steeper axis.
		bool east = abs(n.x) > abs(n.z);
		vec2 side = east ? vec2(place.z, place.y) : vec2(place.x, place.y);
		side = mix(metres, side, step(n.y, 0.75));
		add(color, surface, total, ROCK, w.a, side, 36.0, dFdx(side), dFdy(side));
	}
	if (paved > 0.02) {
		Layer l = read_layer(paving_color_map, paving_detail_map, CONCRETE, metres, 200.0, dx, dy);
		vec3 albedo = paving(metres, l.albedo, big, small);
		float share = paved * paved;
		color += vec4(albedo, l.height) * share;
		surface += vec4(l.slope * 0.6, l.roughness, l.occlusion) * share;
		total += share;
	}
	color /= max(total, 1e-4);
	surface /= max(total, 1e-4);

	// Slow changes in colour over tens and hundreds of metres.
	float green = 1.0 - max(max(w.b, w.a), paved);
	vec3 tint = ground_tint(big, small);
	vec3 albedo = color.rgb * mix(vec3(1.0), tint, green);
	albedo *= 0.82 + 0.36 * big.g;
	albedo = mix(vec3(dot(albedo, vec3(0.3, 0.6, 0.1))), albedo, 1.0 - 0.28 * green);
	albedo = mix(albedo, rice_field(metres, color.rgb, small, dx, dy), w.r);
	// From afar the undergrowth hides the forest floor.
	float cover = w.g * (0.35 + 0.65 * smoothstep(12.0, 70.0, distance)) * smoothstep(0.2, 0.6, small.g + 0.25 * smoothstep(12.0, 70.0, distance));
	albedo = mix(albedo, vec3(0.040, 0.062, 0.016) * (0.7 + 0.8 * small.r), cover);

	vec2 slope = surface.xy * mix(1.0, 0.35, smoothstep(30.0, 220.0, distance));
	// Leaves scatter light in all directions; from afar they never shine.
	float roughness = mix(surface.z, max(surface.z, 0.92), green);
	// Sand stays wet where the waves reach.
	float shore = smoothstep(1.1, 0.35, altitude + (small.r - 0.5) * 0.3) * smoothstep(0.0, 0.35, COLOR.b);
	albedo *= mix(1.0, 0.55, shore);
	roughness = mix(roughness, 0.25, shore * 0.8);
	float pool = smoothstep(0.55, 1.0, wetness) * smoothstep(0.62, 0.75, small.b * 0.5 + (1.0 - color.a) * 0.5)
		* smoothstep(0.97, 0.995, n.y) * max(earth, paved);
	apply_water(albedo, roughness, slope, 0.8, pool);

	if (river > 0.0) {
		// Muddy, slow water: two moving layers of ripples, calmer from afar.
		float seen = smoothstep(2.0, 0.2, length(dx) + length(dy));
		float far = 0.12 + (length(dx) + length(dy)) * 0.5;
		float here = ripple(metres);
		vec2 waves = vec2(ripple(metres + vec2(far, 0.0)) - here, ripple(metres + vec2(0.0, far)) - here) / far;
		waves *= mix(0.03, 0.09, seen) * (1.0 + wetness);
		vec3 silt = mix(vec3(0.085, 0.068, 0.036), vec3(0.040, 0.048, 0.030), shallows);
		albedo = mix(albedo, silt, river);
		slope = mix(slope, waves, river);
		n = normalize(mix(n, vec3(0.0, 1.0, 0.0), river));
		roughness = mix(roughness, mix(0.22, 0.06, seen), river);
		green *= 1.0 - river;
	}

	vec3 bumped = normalize(n + vec3(slope.x, 0.0, -slope.y) * 0.9);
	NORMAL = normalize((VIEW_MATRIX * vec4(bumped, 0.0)).xyz);
	ALBEDO = albedo;
	ROUGHNESS = clamp(max(roughness, green * (1.0 - pool) * 0.75), 0.04, 1.0);
	AO = surface.w;
	AO_LIGHT_AFFECT = 0.4;
	SPECULAR = river > 0.5 ? 0.5 : mix(mix(0.25, 0.5, wetness), 0.08, green * (1.0 - pool));
}
