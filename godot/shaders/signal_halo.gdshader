// Glare around a lit traffic light in the dark. All corners of a square lie in
// one point; UV from -1 to 1 spreads them on the screen. See signal.gdshader.
shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_disabled, shadows_disabled, fog_disabled;

global uniform float night;
global uniform float rain;

varying flat vec3 tint;
varying vec2 corner;

void vertex() {
	int lamp = int(floor(UV2.y * 4.0));
	int lit = int(round(INSTANCE_CUSTOM.x));
	vec3 light[3] = vec3[](vec3(1.0, 0.030, 0.012), vec3(1.0, 0.42, 0.015), vec3(0.015, 1.0, 0.42));
	bool on = lamp == lit || (lamp == 3 && INSTANCE_CUSTOM.y > 0.5);
	corner = vec2(UV.x, 1.0 - UV.y);
	vec3 at = (MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 ahead = normalize((MODELVIEW_MATRIX * vec4(0.0, 0.0, 1.0, 0.0)).xyz);
	float away = length(at);
	float facing = smoothstep(0.1, 0.9, dot(ahead, -at / away));
	// Far lights keep a spark that can be seen.
	float size = COLOR.r * max(0.52 + 0.20 * rain, 0.012 * away);
	float near = smoothstep(1.5, 6.0, away);
	tint = light[clamp(lit, 0, 2)] * night * facing * near * (lamp == 3 ? 0.35 : 1.0) * (0.50 + 0.20 * rain);
	// In front of the cowl, or it would cut the glow in half.
	at *= 1.0 - min(0.32 / away, 0.5);
	at.xy += corner * size * (on ? 1.0 : 0.0);
	VERTEX = (inverse(MODELVIEW_MATRIX) * vec4(at, 1.0)).xyz;
}

void fragment() {
	float r = length(corner);
	float glow = pow(max(1.0 - r, 0.0), 3.0) + 0.9 * exp(-r * r * 38.0);
	ALBEDO = tint * glow;
}
