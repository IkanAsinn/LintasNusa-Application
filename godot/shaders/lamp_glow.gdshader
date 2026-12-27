// Light of the lamps along large roads: glare around the lens (UV2.x = 0) and,
// where no real light reaches any more, the pool on the road (UV2.x = 1).
shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_disabled, shadows_disabled, fog_disabled;

global uniform float night;
global uniform float rain;

varying flat float strength;
varying flat float pool;
varying vec2 corner;

void vertex() {
	corner = UV;
	pool = UV2.x;
	vec3 at = (MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float away = length(at);
	float on = smoothstep(0.20, 0.32, night);
	if (pool > 0.5) {
		// Real lights fade between 90 and 130 m, see scenery.rs.
		strength = on * 0.030 * smoothstep(88.0, 130.0, away) * exp(-away / 900.0);
		// Slopes and banking must not swallow it.
		at *= 0.97;
	} else {
		float size = max(0.55 + 0.35 * rain, 0.0065 * away);
		strength = on * smoothstep(3.0, 14.0, away) * (0.42 + 0.25 * rain) * exp(-away / 2500.0);
		at *= 1.0 - min(0.3 / away, 0.5);
		at.xy += corner * size;
	}
	VERTEX = (inverse(MODELVIEW_MATRIX) * vec4(at, 1.0)).xyz;
}

void fragment() {
	float r = length(corner);
	float glare = pow(max(1.0 - r, 0.0), 3.0) + 0.9 * exp(-r * r * 38.0);
	float spread = pow(max(1.0 - r * r, 0.0), 2.0);
	ALBEDO = vec3(1.0, 0.80, 0.52) * strength * mix(glare, spread, pool);
}
