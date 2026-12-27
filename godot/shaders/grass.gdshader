// Blades of grass, rice and ferny undergrowth close to the camera.
// Instance data: x, y = place in the chunk / 512, z = random, w = kind
// (0 grass, 1 rice, 2 undergrowth).
shader_type spatial;
render_mode cull_disabled, diffuse_burley;

#include "surface.gdshaderinc"

global uniform vec3 eye;
global uniform float grass_distance;
global uniform float wind;

varying vec3 tint;
varying float along;

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	float away = distance(foot.xz, eye.xz);
	float grown = 1.0 - smoothstep(grass_distance * 0.65, grass_distance, away + INSTANCE_CUSTOM.z * 5.0);
	along = UV.y;
	vec2 metres = INSTANCE_CUSTOM.xy * 512.0;
	vec4 big = textureLod(surface_noise, metres / 256.0, 0.0);
	vec4 small = textureLod(surface_noise, metres / 32.0, 0.0);
	if (INSTANCE_CUSTOM.w > 1.5) {
		tint = mix(vec3(0.045, 0.085, 0.018), vec3(0.075, 0.115, 0.025), INSTANCE_CUSTOM.z);
	} else if (INSTANCE_CUSTOM.w > 0.5) {
		vec2 edge;
		tint = rice_color(metres, small, edge) * 1.05;
		grown *= smoothstep(0.5, 0.9, min(edge.x, edge.y));
	} else {
		tint = ground_tint(big, small) * vec3(0.105, 0.150, 0.046) * (0.75 + 0.5 * INSTANCE_CUSTOM.z);
		tint = mix(tint, vec3(0.15, 0.135, 0.066), step(0.88, fract(INSTANCE_CUSTOM.z * 13.0)) * 0.45);
	}
	// Blades widen with distance, so fewer of them still cover the ground.
	VERTEX.xz += NORMAL.xz * UV.x * (1.0 + away * 0.10);
	float t = TIME * 1.7 + metres.x * 0.35 + metres.y * 0.22;
	vec2 bend = vec2(sin(t) + 0.7, cos(t * 0.77)) * wind * 0.28 * along * along;
	VERTEX.xz += bend * VERTEX.y;
	VERTEX *= grown;
	NORMAL = normalize(vec3(NORMAL.x * 0.35, 1.0, NORMAL.z * 0.35));
}

void fragment() {
	vec3 n = FRONT_FACING ? NORMAL : -NORMAL;
	NORMAL = n;
	ALBEDO = tint * mix(0.55, 1.08, along);
	BACKLIGHT = ALBEDO * vec3(0.75, 0.85, 0.35) * along;
	ROUGHNESS = mix(0.75, 0.45, wetness);
	SPECULAR = 0.22 * along;
	AO = mix(0.4, 1.0, along);
	AO_LIGHT_AFFECT = 0.3;
}
