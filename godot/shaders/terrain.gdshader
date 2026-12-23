// Land colours from the map, broken up with noise. UV is metres east and north
// inside a chunk, so every pattern has to repeat within 512 m to match at the
// chunk borders.
shader_type spatial;

uniform float patch_strength = 0.16;
uniform float grain_strength = 0.12;

// Vertex colours are stored as sRGB.
vec3 linear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}

float hash(vec2 cell, float period) {
	cell = mod(cell, period);
	vec3 p = fract(vec3(cell.xyx) * 0.1031);
	p += dot(p, p.yzx + 33.33);
	return fract((p.x + p.y) * p.z);
}

float noise(vec2 p, float period) {
	vec2 cell = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	return mix(
		mix(hash(cell, period), hash(cell + vec2(1.0, 0.0), period), f.x),
		mix(hash(cell + vec2(0.0, 1.0), period), hash(cell + vec2(1.0, 1.0), period), f.x),
		f.y);
}

void fragment() {
	float distance = length(VERTEX);
	float patches = noise(UV / 32.0, 16.0) * 0.6 + noise(UV / 8.0, 64.0) * 0.4;
	// The fine pattern fades out before it gets smaller than a pixel.
	float grain = mix(noise(UV * 2.0, 1024.0), 0.5, smoothstep(20.0, 90.0, distance));
	float shade = 1.0 + (patches - 0.5) * 2.0 * patch_strength + (grain - 0.5) * 2.0 * grain_strength;
	ALBEDO = linear(COLOR.rgb) * shade;
	ROUGHNESS = 0.95;
	SPECULAR = 0.2;
}
