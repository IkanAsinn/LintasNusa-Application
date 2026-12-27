// Shared by terrain and road. Needs surface_noise lookups at 256 and 32 metres.

// Ground of a city: yards of concrete slabs and of paving stones, with stains.
vec3 paving(vec2 metres, vec3 concrete, vec4 big, vec4 small) {
	float pixel = max(fwidth(metres.x), fwidth(metres.y));
	// Chunks are 512 m wide, and patterns have to fit in.
	vec2 slab = metres / 4.0;
	vec2 away = abs(fract(slab + 0.5) - 0.5) * 4.0;
	float joint = smoothstep(0.02 + pixel, 0.02, min(away.x, away.y)) * min(1.0, 0.04 / max(pixel, 0.0001));
	float shade = fract(sin(dot(mod(floor(slab), 128.0), vec2(12.99, 78.23))) * 43758.5);
	concrete = mix(concrete, vec3(dot(concrete, vec3(0.3, 0.6, 0.1))), 0.7);
	vec3 slabs = concrete * (0.80 + 0.22 * shade) * (1.0 - 0.55 * joint);
	vec2 stone = metres / vec2(0.25, 0.125);
	stone.x += 0.5 * mod(floor(stone.y), 2.0);
	vec2 rim = smoothstep(vec2(0.04), vec2(0.12), abs(fract(stone + 0.5) - 0.5));
	float grain = fract(sin(dot(mod(floor(stone), 2048.0), vec2(12.99, 78.23))) * 43758.5);
	float detail = smoothstep(0.10, 0.02, pixel);
	vec3 stones = concrete * mix(vec3(0.74, 0.74, 0.73), vec3(0.80, 0.68, 0.62), smoothstep(0.45, 0.65, big.b));
	stones *= mix(0.80, (0.78 + 0.30 * grain) * mix(0.5, 1.0, rim.x * rim.y), detail);
	vec3 color = mix(slabs, stones, smoothstep(0.50, 0.53, big.r * 0.8 + small.b * 0.2));
	// Dirt, and moss where nobody walks.
	color *= 0.72 + 0.40 * small.g;
	return mix(color, vec3(0.055, 0.062, 0.032), 0.45 * smoothstep(0.62, 0.85, small.r * 0.6 + big.g * 0.4));
}
