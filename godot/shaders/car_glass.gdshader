// Windows and lamp covers: the body's own surface where the mask says glass.
shader_type spatial;
render_mode blend_premul_alpha, cull_disabled, depth_draw_never, shadows_disabled;

#include "car.gdshaderinc"

// Seconds since the wipers last left their rest, and one full sweep.
instance uniform float wiper_angle = 0.0;
instance uniform float wiper_back = 0.0;

// Lamps are all glass before x and behind y, below the heights z and w.
uniform vec4 lamps = vec4(-1.9, 1.95, 0.42, 0.42);
// Windows behind this are dark.
uniform float tint_from = 0.41;
// Dark film on the windows of others, from 0 to 1.
uniform float film = 0.0;
// Foot of the windscreen, its rise per metre of glass, and the wipers.
uniform float screen_foot = 0.405;
uniform float screen_rise = 0.625;
uniform vec2 pivots = vec2(0.58, 0.02);
uniform float blade = 0.55;
const float SWEEP = 1.62;

void vertex() {
	place = VERTEX;
	facing = NORMAL;
}

// Drops on a grid; each cell has its own size, place and lifetime.
vec3 drops(vec2 uv, float cells, float amount, out float cover) {
	vec2 cell = floor(uv * cells);
	vec2 in_cell = fract(uv * cells) - 0.5;
	vec3 r = fract(sin(vec3(dot(cell, vec2(12.99, 78.23)), dot(cell, vec2(39.35, 11.14)), dot(cell, vec2(73.16, 52.24)))) * 43758.5453);
	float life = fract(r.x + TIME * (0.12 + 0.2 * r.y));
	vec2 from = in_cell - (r.yz - 0.5) * 0.5;
	float radius = (0.14 + 0.22 * r.z) * smoothstep(0.0, 0.08, life) * smoothstep(1.0, 0.75, life);
	float d = length(from) / max(radius, 0.001);
	cover = step(r.x, amount) * smoothstep(1.0, 0.8, d);
	return vec3(from / max(radius, 0.001) * cover, cover);
}

void fragment() {
	vec4 m = read_mask();
	if (metres(m.r) >= 0.0 || metres(m.a) < 0.0) {
		discard;
	}
	bool lamp = (place.z < lamps.x && place.y < lamps.z) || (place.z > lamps.y && place.y < lamps.w);
	bool front = place.z < tint_from;
	float facing_eye = abs(dot(normalize(VIEW), NORMAL));
	float opacity = lamp ? 0.04 : (front ? 0.16 : 0.58);
	vec3 tint = lamp && place.z > 0.0 ? vec3(0.16, 0.004, 0.004) : vec3(0.004, 0.006, 0.006);
	if (!lamp) {
		opacity = mix(opacity, front ? 0.80 : 0.96, film);
	}
	if (lamp && place.z > 0.0) {
		opacity = 0.42;
	}
	if (!FRONT_FACING) {
		opacity = front ? 0.07 : 0.40;
	}
	// Ceramic edge around the glass.
	float border = lamp ? 0.0 : smoothstep(-0.016, -0.012, metres(m.r));
	vec3 tilt = vec3(0.0);
	float wet = 0.0;
	if (rain > 0.02 && !lamp) {
		vec2 flat_place = abs(normalize(facing).x) > 0.62 ? place.zy : vec2(place.x, (place.y - screen_foot) / screen_rise);
		float amount = rain;
		// The wipers clear their sector; drops come back until the next pass.
		if (abs(normalize(facing).x) <= 0.62 && place.z < 0.0) {
			for (int i = 0; i < 2; i++) {
				vec2 from = vec2(pivots[i] - flat_place.x, flat_place.y - 0.02);
				float reach = length(from);
				float angle = atan(from.y, from.x);
				if (reach > 0.04 && reach < blade + 0.01 && angle > 0.0 && angle < SWEEP) {
					float behind = wiper_back > 0.5 ? angle - wiper_angle : wiper_angle - angle;
					amount *= behind > 0.0 ? clamp(behind * 0.35, 0.05, 0.7) : 0.75;
				}
			}
		}
		float a;
		float b;
		vec3 large = drops(flat_place, 34.0, amount * 0.55, a);
		vec3 small = drops(flat_place + 0.37, 90.0, amount * 0.8, b);
		tilt = vec3(large.xy + small.xy * 0.7, 0.0);
		wet = max(a, b);
	}
	NORMAL = normalize(NORMAL + tilt * 0.7);
	ALBEDO = mix(tint, vec3(0.006), border);
	ALPHA = clamp(max(opacity, border), 0.0, 1.0);
	ALPHA = mix(ALPHA, 0.22, wet * (1.0 - border) * 0.8);
	ALBEDO = mix(ALBEDO, vec3(0.20, 0.21, 0.22) * 0.6, wet * (1.0 - border) * 0.8);
	PREMUL_ALPHA_FACTOR = 1.0;
	METALLIC = 0.0;
	ROUGHNESS = 0.02;
	SPECULAR = FRONT_FACING ? 0.62 : 0.12;
}
