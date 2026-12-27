// Red lights on the roofs of towers, which warn aircraft. All corners of a
// square lie in one point; UV from -1 to 1 spreads them on the screen.
shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_disabled, shadows_disabled, fog_disabled;

global uniform float night;

varying flat float strength;
varying vec2 corner;

void vertex() {
	corner = UV;
	vec3 at = (MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float away = length(at);
	// Far lights keep a spark that can be seen.
	float size = max(1.1, 0.0045 * away);
	float beat = 0.5 + 0.5 * sin(TIME * 2.6 + INSTANCE_CUSTOM.y * 6.28);
	strength = smoothstep(0.1, 0.5, night) * mix(0.35, 1.0, smoothstep(0.25, 0.8, beat)) * exp(-away / 9000.0);
	at *= 1.0 - min(1.5 / away, 0.5);
	at.xy += corner * size;
	VERTEX = (inverse(MODELVIEW_MATRIX) * vec4(at, 1.0)).xyz;
}

void fragment() {
	float r = length(corner);
	float glow = 0.45 * pow(max(1.0 - r, 0.0), 3.0) + 1.3 * exp(-r * r * 30.0);
	ALBEDO = vec3(1.0, 0.035, 0.015) * glow * strength;
}
