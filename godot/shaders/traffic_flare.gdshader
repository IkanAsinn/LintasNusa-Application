// Glare of lamps that are too small to be seen from afar. Each square turns
// towards the eye; UV2.x is its half size in metres, blue is 1 for headlamps.
shader_type spatial;
render_mode unshaded, blend_add, cull_disabled, depth_draw_never, shadows_disabled, fog_disabled;

instance uniform vec4 front : instance_index(2) = vec4(0.0);
instance uniform vec4 back : instance_index(3) = vec4(0.0);
uniform float night = 0.0;

varying vec3 shine;

void vertex() {
	bool head = COLOR.b > 0.5;
	vec3 at = (MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 ahead = normalize((MODELVIEW_MATRIX * vec4(0.0, 0.0, head ? -1.0 : 1.0, 0.0)).xyz);
	float away = length(at);
	// Seen from the front only, and brightest straight on.
	float facing = clamp(dot(ahead, normalize(-at)), 0.0, 1.0);
	float power = head ? front.x * (0.35 + 3.0 * pow(facing, 24.0)) : back.x * 0.35 + back.y * 1.2;
	vec3 color = head ? vec3(1.0, 0.90, 0.74) : vec3(1.0, 0.03, 0.01);
	shine = color * power * smoothstep(0.0, 0.25, facing) * (0.04 + 0.96 * night) * smoothstep(3.0, 14.0, away);
	// Never smaller than about two pixels.
	float size = UV2.x * (0.6 + 1.2 * facing * facing) + away * 0.0022;
	vec3 corner = at + vec3((UV - 0.5) * 2.0 * size, 0.0);
	// A little closer, so the lamp's own glass does not cover it.
	corner *= 1.0 - 0.25 / max(away, 1.0);
	POSITION = PROJECTION_MATRIX * vec4(corner, 1.0);
}

void fragment() {
	float r = length(UV - 0.5) * 2.0;
	float spot = exp(-r * r * 9.0) + 0.18 * exp(-r * r * 2.2);
	ALBEDO = shine * spot * smoothstep(1.0, 0.7, r);
}
