// Scattering in a round, clear atmosphere, a layer of thick clouds, sun, moon
// and stars. The sun is LIGHT0; its colour at the ground is computed the same
// way in atmosphere.rs.
shader_type sky;
render_mode use_half_res_pass;

uniform sampler2D noise : filter_linear_mipmap, repeat_enable;
uniform sampler3D billows : filter_linear_mipmap, repeat_enable;
uniform vec3 sun_direction = vec3(0.0, 1.0, 0.0);
uniform vec3 moon_direction = vec3(0.0, -1.0, 0.0);
// Sunlight after passing the air, as it hits the clouds.
uniform vec3 sun_color = vec3(1.0);
uniform float cloud_cover = 0.4;
uniform float cloud_dark = 0.0;
uniform float haze = 1.0;
uniform float night = 0.0;
// Metres the camera has moved, so clouds stay in place in the world.
uniform vec2 offset = vec2(0.0);
uniform float cloud_time = 0.0;
// Same fog as on the ground, so the horizon has no seam.
uniform vec3 fog_color = vec3(0.5);
uniform float fog_density = 0.0001;
// Lightning: its light, and where it comes from.
uniform float flash = 0.0;
uniform vec3 flash_direction = vec3(0.0, 1.0, 0.0);

const float GROUND = 6371e3;
const float TOP = 6451e3;
const vec3 RAYLEIGH = vec3(5.8e-6, 13.5e-6, 33.1e-6);
const vec3 OZONE = vec3(0.65e-6, 1.88e-6, 0.085e-6);
const float MIE = 6.0e-6;
const float CLOUD_LOW = 1300.0;
const float CLOUD_HIGH = 2600.0;

float sphere_exit(vec3 p, vec3 d, float radius) {
	float b = dot(p, d);
	return -b + sqrt(max(b * b - dot(p, p) + radius * radius, 0.0));
}

// Air mass towards the sun from a height, without a second loop.
float chapman(float height, float scale, float mu) {
	float c = sqrt(1.5708 * (GROUND + height) / scale);
	float up = c / ((c - 1.0) * max(mu, 0.0) + 1.0);
	if (mu < 0.0) {
		float s = sqrt(1.0 - mu * mu);
		float low = (GROUND + height) * s - GROUND;
		up = 2.0 * c * exp(clamp((height - low) / scale, -50.0, 50.0)) - c / ((c - 1.0) * -mu + 1.0);
	}
	return scale * exp(-height / scale) * max(up, 0.0);
}

vec3 sun_through_air(float height, float mu) {
	vec3 depth = RAYLEIGH * chapman(height, 8000.0, mu) + vec3(MIE * 1.1 * haze) * chapman(height, 1200.0, mu) + OZONE * chapman(height, 15000.0, mu);
	return exp(-min(depth, vec3(60.0)));
}

vec3 air(vec3 dir, vec3 to_sun, int steps) {
	vec3 p = vec3(0.0, GROUND + 50.0, 0.0);
	vec3 d = normalize(vec3(dir.x, max(dir.y, 0.0005), dir.z));
	float far = sphere_exit(p, d, TOP);
	float mu = dot(d, to_sun);
	float phase_r = 0.0597 * (1.0 + mu * mu);
	float g = 0.76;
	float phase_m = 0.119 * (1.0 - g * g) * (1.0 + mu * mu) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5));
	vec3 sum = vec3(0.0);
	vec3 depth = vec3(0.0);
	float before = 0.0;
	for (int i = 1; i <= steps; i++) {
		float t = far * pow(float(i) / float(steps), 2.6);
		float ds = t - before;
		vec3 q = p + d * (before + t) * 0.5;
		before = t;
		float height = length(q) - GROUND;
		float r = exp(-height / 8000.0);
		float m = exp(-height / 1200.0) * haze;
		float o = max(0.0, 1.0 - abs(height - 25000.0) / 15000.0);
		vec3 extinction = RAYLEIGH * r + MIE * 1.1 * m + OZONE * o;
		vec3 middle = exp(-(depth + extinction * ds * 0.5));
		depth += extinction * ds;
		vec3 light = sun_through_air(height, dot(normalize(q), to_sun));
		// The last term stands in for light scattered more than once.
		sum += middle * ds * (light * (RAYLEIGH * r * phase_r + MIE * m * phase_m) + (light + 0.02) * (RAYLEIGH * r + MIE * m) * 0.035);
	}
	return sum * 20.0;
}

float cloud_shape(vec3 p, bool fine) {
	vec2 wind = vec2(9.0, 4.0) * cloud_time;
	float level = (p.y - CLOUD_LOW) / (CLOUD_HIGH - CLOUD_LOW);
	vec2 q = p.xz + offset + wind;
	vec3 v = vec3(q.x, p.y * 1.3, q.y);
	// The flat noise only says where clouds stand. All that is finer comes from
	// the block, or it would hang down from them like curtains.
	float large = textureLod(noise, q / 21000.0, 4.0).r * 0.62 + textureLod(billows, v / 5300.0, 0.0).r * 0.38;
	// Flat bases and round tops.
	float profile = smoothstep(0.0, 0.12, level) * (1.0 - smoothstep(0.15, 1.0, level));
	float body = large - (1.0 - cloud_cover) - (1.0 - profile) * 0.32;
	if (fine && body > -0.12) {
		float mid = textureLod(billows, v / 1700.0, 0.0).g;
		float small = textureLod(billows, v.zxy / 610.0, 0.0).g;
		body -= (1.0 - mid) * 0.15 * (0.5 + level) + (1.0 - small) * 0.08;
	}
	return clamp((body + 0.02) * 5.0, 0.0, 1.0);
}

vec4 clouds(vec3 dir, vec3 to_sun, int steps, vec3 ambient, float jitter) {
	if (dir.y < 0.012) {
		return vec4(0.0);
	}
	float start = CLOUD_LOW / dir.y;
	float stop = CLOUD_HIGH / dir.y;
	float ds = min(stop - start, 9000.0) / float(steps);
	float mu = dot(dir, to_sun);
	// Bright edges towards the sun, softer light elsewhere.
	float phase = mix(0.12, 0.9, pow(max(mu, 0.0), 10.0)) + 0.55;
	float clear = 1.0;
	vec3 sum = vec3(0.0);
	// Long strides through clear air, short ones inside a cloud.
	float t = start + ds * jitter;
	float end = start + ds * float(steps);
	float stride = ds;
	int empty = 1;
	for (int i = 0; i < steps + 24 && t < end; i++) {
		vec3 p = dir * t;
		if (cloud_shape(p, false) <= 0.0) {
			empty++;
			if (empty > 3) {
				stride = ds;
			}
			t += stride;
			continue;
		}
		if (stride == ds && empty > 0) {
			// Back to where the cloud may have begun.
			stride = ds * 0.3;
			t -= ds * 0.7;
			empty = 0;
			continue;
		}
		empty = 0;
		float d = cloud_shape(p, true);
		t += stride;
		if (d <= 0.0) {
			continue;
		}
		float above = 0.0;
		above += cloud_shape(p + to_sun * 120.0, true) * 180.0;
		above += cloud_shape(p + to_sun * 420.0, false) * 420.0;
		float depth = above * 0.010;
		float light = exp(-depth) * 0.75 + exp(-depth * 0.22) * 0.25;
		float powder = 1.0 - 0.6 * exp(-d * 6.0);
		float level = (p.y - CLOUD_LOW) / (CLOUD_HIGH - CLOUD_LOW);
		vec3 lit = sun_color * light * phase * powder + ambient * (0.55 + 0.7 * level);
		lit *= 1.0 - cloud_dark * (0.80 - 0.3 * level);
		float seen = exp(-d * stride * 0.011);
		sum += clear * (1.0 - seen) * lit;
		clear *= seen;
		if (clear < 0.02) {
			break;
		}
	}
	// Far clouds sink into the haze.
	float fade = exp(-start / 38000.0) * smoothstep(0.012, 0.05, dir.y);
	return vec4(sum, 1.0 - clear) * fade;
}

float stars(vec3 dir) {
	vec3 q = dir * 190.0;
	vec3 cell = floor(q);
	float h = fract(sin(dot(cell, vec3(127.1, 311.7, 74.7))) * 43758.5453);
	float near = 1.0 - length(fract(q) - 0.5) * 2.4;
	return h > 0.988 ? max(near, 0.0) * (h - 0.988) * 80.0 : 0.0;
}

void sky() {
	vec3 dir = EYEDIR;
	vec3 day = air(dir, sun_direction, AT_CUBEMAP_PASS ? 10 : 18);
	vec3 moonlight = air(dir, moon_direction, 6) * vec3(0.0022, 0.0026, 0.0036);
	vec3 glow = vec3(0.0011, 0.0013, 0.0021) * night;
	vec3 color = day + moonlight + glow;

	if (AT_HALF_RES_PASS || AT_CUBEMAP_PASS) {
		vec3 ambient = air(vec3(0.3, 0.8, 0.5), sun_direction, 6) * 1.5 + glow * 2.0 + moonlight;
		float jitter = AT_CUBEMAP_PASS ? 0.5 : fract(52.9829189 * fract(dot(floor(FRAGCOORD.xy), vec2(0.06711056, 0.00583715))));
		vec4 c = clouds(dir, sun_direction.y > -0.06 ? sun_direction : moon_direction, AT_CUBEMAP_PASS ? 8 : 40, ambient, jitter);
		if (AT_CUBEMAP_PASS) {
			color = color * (1.0 - c.a) + c.rgb;
		} else {
			color = c.rgb;
			ALPHA = c.a;
		}
	} else {
		float up = smoothstep(-0.01, 0.02, dir.y);
		float size = dot(dir, sun_direction);
		vec3 disc = sun_through_air(50.0, max(sun_direction.y, 0.0)) * smoothstep(0.999962, 0.999974, size) * 90.0;
		float moon = smoothstep(0.99995, 0.99996, dot(dir, moon_direction)) * night;
		color += (disc + vec3(0.55, 0.53, 0.48) * moon) * up;
		vec4 c = HALF_RES_COLOR;
		// Points of light drown in the thinnest cloud.
		color += vec3(stars(dir)) * night * 0.35 * up * pow(1.0 - c.a, 5.0);
		color = color * (1.0 - c.a) + c.rgb;
	}
	// Below the horizon: hazy sea, only seen by reflections.
	if (dir.y < 0.0) {
		color = mix(color, color * vec3(0.35, 0.42, 0.45), smoothstep(0.0, -0.25, dir.y));
	}
	if (!AT_HALF_RES_PASS) {
		float fog = 1.0 - exp(-fog_density * 900.0 / max(dir.y, 0.004));
		color = mix(color, fog_color, fog * smoothstep(0.0001, 0.0008, fog_density));
	}
	if (flash > 0.001 && !AT_HALF_RES_PASS && !AT_CUBEMAP_PASS) {
		// Clouds glow around the strike, and a little everywhere.
		float close = pow(max(dot(dir, flash_direction), 0.0), 6.0);
		vec2 fold = textureLod(noise, dir.xz / (abs(dir.y) + 0.25) * 0.31 + offset / 9000.0, 2.0).rg;
		color += vec3(0.72, 0.80, 1.0) * flash * (0.35 + 1.1 * fold.x) * (0.14 + 1.25 * close);
	}
	COLOR = color;
}
