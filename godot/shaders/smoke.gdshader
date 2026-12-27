// Puffs of black smoke. They only take light and give none, so they are dark at
// night.
shader_type spatial;
render_mode cull_disabled, depth_draw_never, shadows_disabled, diffuse_lambert, specular_disabled;

global uniform sampler2D surface_noise : filter_linear_mipmap, repeat_enable;
uniform sampler2D depth : hint_depth_texture, filter_nearest;
uniform vec3 tint : source_color = vec3(0.03);
uniform float opacity = 0.6;

varying float random;
varying flat vec2 centre;

void vertex() {
	random = INSTANCE_CUSTOM.z;
	float turn = INSTANCE_CUSTOM.x;
	mat2 spin = mat2(vec2(cos(turn), sin(turn)), vec2(-sin(turn), cos(turn)));
	float size = length(MODEL_MATRIX[0].xyz);
	vec3 middle = (VIEW_MATRIX * vec4(MODEL_MATRIX[3].xyz, 1.0)).xyz;
	centre = middle.xy;
	MODELVIEW_MATRIX = mat4(vec4(size, 0.0, 0.0, 0.0), vec4(0.0, size, 0.0, 0.0), vec4(0.0, 0.0, size, 0.0), vec4(middle, 1.0));
	VERTEX.xy = spin * VERTEX.xy;
	NORMAL = vec3(0.0, 0.0, 1.0);
}

void fragment() {
	vec2 off = (UV - 0.5) * 2.0;
	float d = length(off);
	vec2 place = UV * 0.13 + vec2(random, random * 7.3);
	float cloud = mix(texture(surface_noise, place).r, texture(surface_noise, place * 2.7).r, 0.35);
	float shape = smoothstep(1.0, 0.15, d + (cloud - 0.5) * 1.5) * smoothstep(1.0, 0.75, d);
	// Fades where it meets the ground or a body instead of being cut off.
	float behind = textureLod(depth, SCREEN_UV, 0.0).r;
	vec4 p = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, behind, 1.0);
	// Before the sky there is nothing to meet.
	float gap = behind > 0.0 ? VERTEX.z - p.z / p.w : 1.0;
	ALBEDO = tint * (0.4 + 1.2 * cloud);
	// Nobody gets a black screen from a puff right before the lens.
	ALPHA = min(shape * COLOR.a * opacity * smoothstep(0.0, 0.25, gap) * smoothstep(0.3, 2.5, -VERTEX.z), 1.0);
	// Lighter where a billow faces the light. The quad is turned, its middle is not.
	vec2 side = (VERTEX.xy - centre) / max(length(VERTEX.xy - centre), 1e-4) * d;
	vec3 up = (VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz;
	NORMAL = normalize(vec3(side, 0.6) + up * 0.6);
}
