// The glass of a car. With BENDS_LIGHT, drops on it show what is behind them.
#include "car.gdshaderinc"

// Where the wipers are, and whether they are on their way back.
instance uniform float wiper_angle = 0.0;
instance uniform float wiper_back = 0.0;
// Share of the drops that have come back since the last pass.
instance uniform float wiper_rest = 0.75;
// Water on the windscreen from 0 to 1, or below 0 to go by the rain.
instance uniform float screen_water = -1.0;
// How far drops have run down the windscreen, in metres of glass.
instance uniform float screen_run = 0.0;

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

#ifdef BENDS_LIGHT
uniform sampler2D screen_picture : hint_screen_texture, filter_linear_mipmap, repeat_disable;
#endif

// Rivulets on a windscreen nobody wipes: slope of the water, and its cover.
vec3 rivulets(vec2 uv, float amount, out float cover) {
	float columns = 26.0;
	float column = floor(uv.x * columns);
	vec3 c = fract(sin(vec3(column * 12.99, column * 39.35, column * 73.16) + 1.7) * 43758.5453);
	float down = uv.y * 3.4 + screen_run * (0.6 + c.x) * 3.4 + c.y * 9.0;
	vec2 id = vec2(column, floor(down));
	vec3 r = fract(sin(vec3(dot(id, vec2(12.99, 78.23)), dot(id, vec2(39.35, 11.14)), dot(id, vec2(73.16, 52.24)))) * 43758.5453);
	float along = fract(down);
	float middle = 0.5 + (c.z - 0.5) * 0.4 + 0.13 * sin(uv.y * 31.0 + c.y * 40.0) + 0.06 * sin(uv.y * 77.0 + c.x * 70.0);
	float across = fract(uv.x * columns) - middle;
	// Fat at the lower end, thin where it came from.
	float width = 0.24 * smoothstep(0.02, 0.10, along) * mix(1.0, 0.30, smoothstep(0.10, 0.5, along)) * smoothstep(1.0, 0.7, along) * (0.6 + 0.6 * r.y);
	float d = across / max(width, 0.001);
	cover = step(r.x, amount) * smoothstep(1.0, 0.75, abs(d)) * step(0.001, width);
	return vec3(d, (along - 0.08) * -2.0 * step(along, 0.2), 0.0) * cover;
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
	if ((rain > 0.02 || screen_water > 0.02) && !lamp) {
		vec2 flat_place = abs(normalize(facing).x) > 0.62 ? place.zy : vec2(place.x, (place.y - screen_foot) / screen_rise);
		float amount = min(rain, 1.0);
		bool windscreen = abs(normalize(facing).x) <= 0.62 && place.z < 0.0;
		if (windscreen && screen_water >= 0.0) {
			amount = screen_water;
		}
		// The wipers clear their sector; drops come back until the next pass.
		if (windscreen) {
			for (int i = 0; i < 2; i++) {
				vec2 from = vec2(pivots[i] - flat_place.x, flat_place.y - 0.02);
				float reach = length(from);
				float angle = atan(from.y, from.x);
				if (reach > 0.04 && reach < blade + 0.01 && angle > 0.0 && angle < SWEEP) {
					// How long ago the blade was here, as an angle.
					float ago = wiper_angle - angle;
					if (wiper_back > 0.5) {
						ago = angle > wiper_angle ? angle - wiper_angle : 2.0 * SWEEP - angle - wiper_angle;
					}
					amount *= ago > 0.0 ? clamp(ago * 0.12, 0.03, wiper_rest) : wiper_rest;
				}
			}
		}
		float a;
		float b;
		vec3 large = drops(flat_place, 34.0, amount * 0.55, a);
		vec3 small = drops(flat_place + 0.37, 90.0, amount * 0.8, b);
		tilt = vec3(large.xy + small.xy * 0.7, 0.0);
		wet = max(a, b);
		if (windscreen && screen_water >= 0.0) {
			float c;
			vec3 run = rivulets(flat_place, (amount - 0.18) * 0.9, c);
			tilt = mix(tilt, vec3(run.xy, 0.0), c);
			wet = max(wet, c);
		}
	}
	NORMAL = normalize(NORMAL + tilt * 0.7);
	ALBEDO = mix(tint, vec3(0.006), border);
	ALPHA = clamp(max(opacity, border), 0.0, 1.0);
	ALPHA = mix(ALPHA, 0.22, wet * (1.0 - border) * 0.8);
	ALBEDO = mix(ALBEDO, vec3(0.20, 0.21, 0.22) * 0.6, wet * (1.0 - border) * 0.8);
#ifdef BENDS_LIGHT
	if (wet * (1.0 - border) > 0.01) {
		// Each drop is a small lens that shows the road upside down.
		vec2 bent = clamp(SCREEN_UV + vec2(tilt.x, -tilt.y) * vec2(0.045, 0.08), vec2(0.002), vec2(0.998));
		vec3 seen = textureLod(screen_picture, bent, 1.0).rgb;
		seen *= 0.96 - 0.40 * smoothstep(0.45, 1.1, dot(tilt, tilt));
		EMISSION = seen * wet;
		ALBEDO = vec3(0.0);
		ALPHA = mix(ALPHA, 1.0, wet);
	}
#endif
	PREMUL_ALPHA_FACTOR = 1.0;
	METALLIC = 0.0;
	ROUGHNESS = 0.02;
	SPECULAR = FRONT_FACING ? 0.62 : 0.12;
}
