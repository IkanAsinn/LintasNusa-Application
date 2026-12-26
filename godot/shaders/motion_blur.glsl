#[compute]
#version 450

// What the picture sees while the shutter is open. The engine knows how far
// everything moved since the last frame, so the own car stays sharp while the
// road, the wheels and other vehicles run.

layout(local_size_x = 8, local_size_y = 8, local_size_z = 1) in;

layout(set = 0, binding = 0) uniform sampler2D picture;
// Where a point was one frame ago, less where it is, in parts of the picture.
layout(set = 0, binding = 1) uniform sampler2D velocity;
// 0 is infinitely far, 1 is right before the lens.
layout(set = 0, binding = 2) uniform sampler2D depth;
layout(rgba16f, set = 0, binding = 3) uniform restrict writeonly image2D result;
// The longest streak in and around each tile of the picture.
layout(set = 0, binding = 4) uniform sampler2D longest_near;

layout(push_constant, std430) uniform Params {
	// The sky has no velocity of its own: from a direction now to one frame ago.
	vec4 turn[3];
	ivec2 size;
	// How long the shutter is open, in frames.
	float open_for;
	// No streak is longer, in heights of the picture.
	float longest;
	// 0 finds the longest streaks, 1 blurs, 2 brings the result back.
	int stage;
} params;

// Same as in motion_blur.rs.
const int TILE = 32;
const int SAMPLES = 8;

vec2 sky_velocity(vec2 uv) {
	vec3 ray = vec3(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, -1.0);
	vec3 was = vec3(dot(params.turn[0].xyz, ray), dot(params.turn[1].xyz, ray), dot(params.turn[2].xyz, ray));
	if (was.z > -1e-3) {
		return vec2(0.0);
	}
	vec2 at = was.xy / -was.z;
	return vec2(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5) - uv;
}

// Length and direction of the streak through a point, in pixels.
vec2 streak(vec2 uv, float far) {
	vec2 v = far <= 0.0 ? sky_velocity(uv) : textureLod(velocity, uv, 0.0).xy;
	v *= params.open_for * vec2(params.size);
	float most = params.longest * float(params.size.y);
	float extent = length(v);
	return extent > most ? v * (most / extent) : v;
}

void find_longest(ivec2 tile) {
	ivec2 from = max(tile * TILE - TILE, ivec2(0));
	ivec2 to = min(tile * TILE + 2 * TILE, params.size);
	vec2 found = vec2(0.0);
	for (int y = from.y + 1; y < to.y; y += 4) {
		for (int x = from.x + 1; x < to.x; x += 4) {
			vec2 uv = (vec2(x, y) + 0.5) / vec2(params.size);
			vec2 way = streak(uv, textureLod(depth, uv, 0.0).x);
			if (dot(way, way) > dot(found, found)) {
				found = way;
			}
		}
	}
	imageStore(result, tile, vec4(found, 0.0, 0.0));
}

void main() {
	ivec2 pixel = ivec2(gl_GlobalInvocationID.xy);
	if (params.stage == 0) {
		if (all(lessThan(pixel * TILE, params.size))) {
			find_longest(pixel);
		}
		return;
	}
	if (any(greaterThanEqual(pixel, params.size))) {
		return;
	}
	vec2 size = vec2(params.size);
	vec2 uv = (vec2(pixel) + 0.5) / size;
	vec4 here = textureLod(picture, uv, 0.0);
	if (params.stage == 2) {
		imageStore(result, pixel, here);
		return;
	}
	// Each pixel starts elsewhere on its streak, else copies would show.
	float jitter = fract(52.9829189 * fract(dot(vec2(pixel), vec2(0.06711056, 0.00583715)))) - 0.5;
	// The same between tiles, else their borders would show.
	vec2 aside = vec2(jitter, fract(jitter * 7.0 + 0.5) - 0.5) * float(TILE) * 0.5;
	ivec2 tile = clamp((pixel + ivec2(aside)) / TILE, ivec2(0), textureSize(longest_near, 0) - 1);
	vec2 fastest = texelFetch(longest_near, tile, 0).xy;
	if (dot(fastest, fastest) < 0.7) {
		imageStore(result, pixel, here);
		return;
	}
	float deep = textureLod(depth, uv, 0.0).x;
	vec2 own = streak(uv, deep);
	float own_reach = length(own) * 0.5;
	vec3 sum = here.rgb;
	float weight = 1.0;
	for (int i = 0; i < 2 * SAMPLES; i++) {
		// Half of them along what this point does, half along what may come
		// over it from beside.
		vec2 way = (i & 1) == 0 ? own : fastest;
		float t = (float(i / 2) + 0.5 + jitter) / float(SAMPLES) - 0.5;
		vec2 at = uv + way * t / size;
		if (any(lessThan(at, vec2(0.0))) || any(greaterThan(at, vec2(1.0)))) {
			continue;
		}
		float away = abs(t) * length(way);
		float there = textureLod(depth, at, 0.0).x;
		// What stands before this point covers it if its own streak comes this
		// far, else the sharp car would leave a ghost on the road. What is
		// behind shows through only as far as this point itself moves.
		float reach = there > deep * 1.05 + 1e-6 ? length(streak(at, there)) * 0.5 : own_reach;
		float share = clamp(reach - away + 0.5, 0.0, 1.0);
		sum += textureLod(picture, at, 0.0).rgb * share;
		weight += share;
	}
	imageStore(result, pixel, vec4(sum / weight, here.a));
}
