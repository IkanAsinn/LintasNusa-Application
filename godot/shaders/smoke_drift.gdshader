// Way of a puff of exhaust smoke. The node stands still in the world, so the
// puffs stay where they are while the vehicle drives on.
shader_type particles;

// Ends of the pipes in this and in the last frame. The same one twice if the
// vehicle has only one.
uniform vec3 outlets[2];
uniform vec3 before[2];
uniform vec3 jet;
uniform vec3 carried;
uniform float soot = 0.0;
// Middle of the vehicle, and its right and back as long as half its size.
uniform vec3 middle;
uniform vec3 right = vec3(1.0, 0.0, 0.0);
uniform vec3 back = vec3(0.0, 0.0, 1.0);

uniform vec2 size = vec2(0.16, 1.9);
uniform float drag = 3.2;
uniform float rise = 0.75;
uniform vec3 breeze;

float hash(uint n) {
	n = (n ^ 61u) ^ (n >> 16u);
	n *= 9u;
	n ^= n >> 4u;
	n *= 0x27d4eb2du;
	n ^= n >> 15u;
	return float(n) / 4294967295.0;
}

float width(float age) {
	// Fast at first, then slower and slower.
	return mix(size.x, size.y, pow(age, 0.65));
}

void start() {
	uint n = NUMBER * 7u + RANDOM_SEED;
	vec3 r = vec3(hash(n), hash(n + 1u), hash(n + 2u)) * 2.0 - 1.0;
	int pipe = int(INDEX % 2u);
	// Born anywhere on the way since the last frame, or it would come in clumps.
	vec3 at = mix(before[pipe], outlets[pipe], hash(n + 3u));
	VELOCITY = carried + jet * (0.8 + 0.3 * hash(n + 4u)) + r * (0.1 + 0.14 * length(jet));
	TRANSFORM = mat4(1.0);
	TRANSFORM[3].xyz = at + r * 0.02;
	CUSTOM = vec4(hash(n + 5u) * 6.283, 0.0, hash(n + 6u), soot);
	COLOR = vec4(1.0, 1.0, 1.0, 0.0);
	ACTIVE = soot > 0.004;
}

void process() {
	float age = min(CUSTOM.y + DELTA / LIFETIME, 1.0);
	CUSTOM.y = age;
	float seed = CUSTOM.z * 6.283;
	CUSTOM.x += (CUSTOM.z - 0.5) * 1.6 * DELTA;
	float t = age * LIFETIME;
	vec3 air = breeze + vec3(sin(t * 2.3 + seed), 0.4 * sin(t * 3.1 + seed * 2.0), cos(t * 1.9 + seed * 3.0)) * 0.28;
	// Hot gas rises, but not through the floor of the vehicle above it.
	vec3 off = TRANSFORM[3].xyz - middle;
	bool below = abs(dot(off, right)) < dot(right, right) && abs(dot(off, back)) < dot(back, back);
	air.y += below ? 0.0 : rise;
	VELOCITY = air + (VELOCITY - air) * exp(-drag * DELTA);
	if (below) {
		VELOCITY.y = min(VELOCITY.y, 0.0);
	}
	float wide = width(age) * (0.8 + 0.4 * CUSTOM.z);
	TRANSFORM[0].xyz = vec3(wide, 0.0, 0.0);
	TRANSFORM[1].xyz = vec3(0.0, wide, 0.0);
	TRANSFORM[2].xyz = vec3(0.0, 0.0, wide);
	// The same soot in ever more air.
	COLOR.a = CUSTOM.w * smoothstep(0.0, 0.03, age) * pow(1.0 - age, 1.2);
}
