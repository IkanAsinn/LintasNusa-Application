// Shared by terrain and road. Patterns are laid out in metres inside a chunk and
// have to repeat within 512 m, so neighbouring chunks match.

global uniform sampler2D surface_noise : filter_linear_mipmap_anisotropic, repeat_enable;
// 0 dry, 1 soaked. Puddles appear above about 0.5.
global uniform float wetness;
global uniform float rain;

struct Layer {
	vec3 albedo;
	float height;
	vec2 slope;
	float roughness;
	float occlusion;
};

// Two shifted copies, chosen by large soft noise, hide the repetition.
Layer read_layer(sampler2DArray color_map, sampler2DArray detail_map, float index, vec2 metres, float repeats, vec2 dx, vec2 dy) {
	vec2 uv = metres * repeats / 512.0;
	dx *= repeats / 512.0;
	dy *= repeats / 512.0;
	float pick = texture(surface_noise, metres / 128.0).r * 6.0;
	float cell = floor(pick);
	vec2 shift_a = fract(sin(vec2(cell * 127.1, cell * 311.7)) * 43.7585);
	vec2 shift_b = fract(sin(vec2((cell + 1.0) * 127.1, (cell + 1.0) * 311.7)) * 43.7585);
	vec4 color_a = textureGrad(color_map, vec3(uv + shift_a, index), dx, dy);
	vec4 color_b = textureGrad(color_map, vec3(uv + shift_b, index), dx, dy);
	float t = smoothstep(0.25, 0.75, fract(pick) + 0.3 * (color_b.a - color_a.a));
	vec4 color = mix(color_a, color_b, t);
	vec4 detail = t < 0.5
		? textureGrad(detail_map, vec3(uv + shift_a, index), dx, dy)
		: textureGrad(detail_map, vec3(uv + shift_b, index), dx, dy);
	return Layer(color.rgb, color.a, detail.rg * 2.0 - 1.0, detail.b, detail.a);
}

// Weights sharpened by height, so gravel shows between grass blades.
float height_weight(float weight, float height) {
	return weight * weight * (0.15 + height);
}

// Darker and shinier when wet; `pool` is standing water from 0 to 1.
void apply_water(inout vec3 albedo, inout float roughness, inout vec2 slope, float porosity, float pool) {
	float wet = clamp(wetness * 1.6, 0.0, 1.0);
	albedo *= mix(1.0, 0.55, wet * porosity);
	roughness = mix(roughness, roughness * 0.55, wet);
	roughness = mix(roughness, 0.04, pool);
	slope *= 1.0 - pool;
	albedo *= 1.0 - 0.45 * pool;
}

// Rings of raindrops on standing water, as a slope.
vec2 rain_rings(vec2 metres, float time) {
	vec2 total = vec2(0.0);
	for (int i = 0; i < 2; i++) {
		vec2 p = metres * 6.0 + float(i) * 17.3;
		vec2 cell = floor(p);
		vec2 random = fract(sin(vec2(dot(cell, vec2(127.1, 311.7)), dot(cell, vec2(269.5, 183.3)))) * 43758.5453);
		vec2 away = fract(p) - 0.25 - 0.5 * random;
		float age = fract(time * 1.4 + random.x * 7.0 + random.y);
		float r = length(away);
		float ring = sin((r - age * 0.5) * 45.0) * smoothstep(0.09, 0.0, abs(r - age * 0.5));
		total += away / max(r, 0.01) * ring * (1.0 - age);
	}
	return total * rain * 0.35;
}

// Slow change between lush and dry grass.
vec3 ground_tint(vec4 big, vec4 small) {
	return mix(vec3(0.52, 0.63, 0.44), vec3(0.80, 0.76, 0.60), smoothstep(0.15, 0.85, big.r * 0.65 + small.r * 0.35));
}

// Colour of the rice plot at a place, and the distance to its dikes.
vec3 rice_color(vec2 metres, vec4 noise, out vec2 to_edge) {
	vec2 bent = metres + vec2(sin(metres.y * 0.0245437 * 2.0), sin(metres.x * 0.0245437 * 3.0)) * 5.0;
	float row = floor(bent.y / 32.0);
	vec2 plot = vec2(bent.x + mod(row, 16.0) * 27.0, bent.y) / vec2(64.0, 32.0);
	vec2 cell = vec2(mod(floor(plot.x), 8.0), mod(row, 16.0));
	vec2 r = fract(sin(vec2(dot(cell, vec2(127.1, 311.7)), dot(cell, vec2(269.5, 183.3)))) * 43758.5453);
	to_edge = (0.5 - abs(fract(plot) - 0.5)) * vec2(64.0, 32.0);
	vec3 base = r.x < 0.35 ? vec3(0.115, 0.215, 0.030) : (r.x < 0.8 ? vec3(0.060, 0.125, 0.018) : vec3(0.300, 0.225, 0.055));
	return base * (0.75 + 0.3 * r.y + 0.2 * noise.r);
}
