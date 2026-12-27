// Soft puffs of dust or spray behind the wheels.
shader_type spatial;
render_mode cull_disabled, depth_draw_never, shadows_disabled, diffuse_lambert, specular_disabled;

global uniform sampler2D surface_noise : filter_linear_mipmap, repeat_enable;
uniform sampler2D depth : hint_depth_texture, filter_nearest;
instance uniform vec4 tint = vec4(1.0);

varying float random;

void vertex() {
	random = fract(float(INSTANCE_ID) * 0.618);
	float turn = INSTANCE_CUSTOM.x;
	mat2 spin = mat2(vec2(cos(turn), sin(turn)), vec2(-sin(turn), cos(turn)));
	float size = length(MODEL_MATRIX[0].xyz);
	vec3 middle = (VIEW_MATRIX * vec4(MODEL_MATRIX[3].xyz, 1.0)).xyz;
	MODELVIEW_MATRIX = mat4(vec4(size, 0.0, 0.0, 0.0), vec4(0.0, size, 0.0, 0.0), vec4(0.0, 0.0, size, 0.0), vec4(middle, 1.0));
	VERTEX.xy = spin * VERTEX.xy;
	NORMAL = vec3(0.0, 0.0, 1.0);
}

void fragment() {
	float d = length(UV - 0.5) * 2.0;
	float cloud = texture(surface_noise, UV * 0.11 + random).r;
	float shape = smoothstep(1.0, 0.1, d + (cloud - 0.5) * 0.9);
	// Fades where it meets the ground instead of being cut off.
	float behind = textureLod(depth, SCREEN_UV, 0.0).r;
	vec4 p = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, behind, 1.0);
	float gap = VERTEX.z - p.z / p.w;
	ALBEDO = tint.rgb;
	ALPHA = shape * COLOR.a * tint.a * smoothstep(0.0, 0.35, gap);
	NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz);
}
