// Streaks of rain in a box that moves with the camera. Each drop keeps its
// place in the world and comes back at the other side of the box.
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, shadows_disabled, skip_vertex_transform;

global uniform vec3 eye;
global uniform vec3 eye_motion;
global uniform vec3 rain_fall;
// How fast the drops fall, with the wind in them.
uniform vec3 drift = vec3(0.96, -8.0, 0.4);
global uniform float night;

const vec3 BOX = vec3(22.0, 14.0, 22.0);
// How long the eye gathers light, which gives the streaks their length.
const float SHUTTER = 0.022;

varying float fade;

void vertex() {
	vec3 random = MODEL_MATRIX[3].xyz;
	float pace = 0.85 + 0.3 * random.x;
	vec3 p = mod(random * BOX + rain_fall - eye, BOX) - BOX * 0.5;
	float near = length(p);
	vec3 velocity = drift * pace - eye_motion;
	vec3 streak = velocity * SHUTTER;
	float len = max(length(streak), 0.02);
	vec3 along = streak / len;
	vec3 across = normalize(cross(along, normalize(p)));
	// At least about a pixel wide, or distant drops flicker.
	float width = max(0.0022, near * 0.0009);
	p += across * (UV.x - 0.5) * width + along * (UV.y - 0.5) * min(len, 1.2);
	VERTEX = (VIEW_MATRIX * vec4(eye + p, 1.0)).xyz;
	// None inside the car or against the lens, and a soft end of the box.
	fade = smoothstep(1.6, 2.6, near) * smoothstep(BOX.x * 0.5, BOX.x * 0.3, near) * 0.0022 / width;
}

void fragment() {
	float shape = sin(UV.x * PI) * sin(UV.y * PI);
	ALBEDO = mix(vec3(0.72, 0.76, 0.80), vec3(0.05, 0.055, 0.065), night);
	ALPHA = shape * fade * 0.42;
}
