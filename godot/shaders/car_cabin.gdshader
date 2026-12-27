// The inside of a car. The material comes from UV.x in steps of 4 (see
// tools/assets/cabinkit.py): 0 plain, 1 a picture of cabin.webp with holes, 2
// wood, 5 grained plastic, 6 leather, 7 woven cloth, 8 felt, 9 carpet, 10
// stitches, 11 brushed metal, 12 gloss, 13 a screen, 14 a grille with holes.
// COLOR.a is how open a place lies. Roughness and metal are in UV2.
shader_type spatial;

uniform sampler2DArray cloth_color : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2DArray cloth_detail : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D print : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
global uniform float day_hour;
// Whether the lamps are on.
uniform float lit = 0.0;

const vec2 SHEET = vec2(2048.0, 1280.0);

varying vec3 place;
varying vec3 facing;
varying flat int kind;

// Layer of cabin_*.webp, repeats in a metre, strength of the relief.
const vec4 CLOTHS[7] = {
	vec4(0.0, 4.0, 0.90, 0.0), // grained plastic
	vec4(0.0, 2.6, 1.10, 0.0), // leather
	vec4(1.0, 5.5, 1.20, 1.0), // woven
	vec4(2.0, 7.0, 0.70, 1.0), // felt
	vec4(3.0, 3.2, 1.00, 1.0), // carpet
	vec4(0.0, 1.0, 0.00, 0.0),
	vec4(5.0, 4.0, 0.35, 0.0) // brushed
};

void vertex() {
	place = VERTEX;
	facing = NORMAL;
	kind = int(UV.x / 4.0 + 0.001);
}

float figure(vec2 p, int which) {
	if (p.x < 0.0 || p.x > 1.0 || p.y < 0.0 || p.y > 1.0) {
		return 0.0;
	}
	vec2 at = vec2(1152.0 + (float(which) + p.x) * 64.0, 384.0 + p.y * 128.0);
	return textureLod(print, at / SHEET, 1.0).a;
}

// Hours and minutes in a rectangle given in pixels of the sheet.
float clock_at(vec2 pixel, vec2 corner, vec2 size) {
	vec2 p = (pixel - corner) / size * vec2(5.0, 1.0);
	int slot = int(floor(p.x));
	if (slot < 0 || slot > 4) {
		return 0.0;
	}
	int minutes = int(day_hour * 60.0 + 0.01) % 1440;
	int digits[5] = { minutes / 600, minutes / 60 % 10, 10, minutes % 60 / 10, minutes % 10 };
	return figure(vec2(fract(p.x), p.y), digits[slot]);
}

void fragment() {
	vec3 color = COLOR.rgb;
	float rough = UV2.x;
	float metal = UV2.y;
	float open = COLOR.a;
	vec2 uv = vec2(UV.x - 4.0 * float(kind), UV.y);
	SPECULAR = 0.42;
	if (kind == 1 || kind == 13) {
		vec4 ink = texture(print, uv);
		vec2 pixel = uv * SHEET;
		if (kind == 1) {
			if (ink.a < 0.35) {
				discard;
			}
			color = ink.rgb * color;
			// Switches glow when the lamps are on.
			EMISSION = color * vec3(1.0, 0.86, 0.62) * lit * 0.55;
		} else {
			bool tablet = pixel.x < 1024.0;
			float time = tablet ? clock_at(pixel, vec2(836.0, 8.0), vec2(170.0, 48.0)) : clock_at(pixel, vec2(1652.0, 24.0), vec2(330.0, 84.0));
			ink.rgb = mix(ink.rgb, tablet ? vec3(0.85) : vec3(0.06, 0.82, 0.45), time);
			color = vec3(0.01);
			metal = 0.0;
			EMISSION = ink.rgb * mix(0.85, 0.35, lit);
			SPECULAR = 0.5;
		}
	} else if (kind == 2) {
		vec3 grain = texture(cloth_color, vec3(uv * 1.5, 4.0)).rgb;
		color *= pow(grain, vec3(1.5)) * vec3(0.62, 0.36, 0.20);
		CLEARCOAT = 0.8;
		CLEARCOAT_ROUGHNESS = 0.04;
		rough = 0.4;
	} else if (kind == 10) {
		// Stitches of 5 mm with gaps of 1.6 mm.
		if (fract(UV.y / 0.0066) > 0.76) {
			discard;
		}
	} else if (kind == 12) {
		CLEARCOAT = 0.5;
		CLEARCOAT_ROUGHNESS = 0.03;
	} else if (kind == 14) {
		vec2 p = place.zy * 210.0;
		p.x += 0.5 * mod(floor(p.y), 2.0);
		float hole = smoothstep(0.36, 0.27, length(fract(p) - 0.5));
		float far = clamp(fwidth(p.y) * 1.2, 0.0, 1.0);
		hole = mix(hole, 0.3, far);
		color *= 1.0 - 0.92 * hole;
		rough = mix(rough, 1.0, hole);
	} else if (kind >= 5 && kind <= 11) {
		vec4 how = CLOTHS[kind - 5];
		vec3 n = normalize(facing);
		vec3 share = pow(abs(n), vec3(6.0));
		share /= share.x + share.y + share.z;
		vec3 p = place * how.y;
		vec4 detail = vec4(0.0);
		vec3 tone = vec3(0.0);
		vec3 slope = vec3(0.0);
		// From the three sides, as the parts have no coordinates of their own.
		if (share.x > 0.02) {
			vec4 d = texture(cloth_detail, vec3(p.zy, how.x));
			detail += d * share.x;
			tone += texture(cloth_color, vec3(p.zy, how.x)).rgb * share.x;
			slope += vec3(0.0, d.g * 2.0 - 1.0, d.r * 2.0 - 1.0) * share.x;
		}
		if (share.y > 0.02) {
			vec4 d = texture(cloth_detail, vec3(p.xz, how.x));
			detail += d * share.y;
			tone += texture(cloth_color, vec3(p.xz, how.x)).rgb * share.y;
			slope += vec3(d.r * 2.0 - 1.0, 0.0, d.g * 2.0 - 1.0) * share.y;
		}
		if (share.z > 0.02) {
			vec4 d = texture(cloth_detail, vec3(p.xy, how.x));
			detail += d * share.z;
			tone += texture(cloth_color, vec3(p.xy, how.x)).rgb * share.z;
			slope += vec3(d.r * 2.0 - 1.0, d.g * 2.0 - 1.0, 0.0) * share.z;
		}
		vec3 bent = normalize(n + slope * how.z);
		// The normal of the mesh in model space, turned the way the camera sees it.
		NORMAL = normalize((VIEW_MATRIX * MODEL_MATRIX * vec4(bent, 0.0)).xyz) * (FRONT_FACING ? 1.0 : -1.0);
		// The textures are grey around 0.21.
		color *= mix(1.0, dot(tone, vec3(0.333)) / 0.214, how.w > 0.5 ? 0.85 : 0.35);
		rough = clamp(rough + (detail.b - 0.5) * 0.25, 0.05, 1.0);
		if (how.w > 0.5) {
			// Loose threads catch light at the edges.
			RIM = 0.25;
			RIM_TINT = 0.7;
			SPECULAR = 0.2;
		}
	}
	// Light bounces around in here and loses the blue of the sky.
	ALBEDO = color * vec3(1.10, 1.0, 0.84) * mix(0.55, 1.0, open);
	ROUGHNESS = rough;
	METALLIC = metal;
	// The roof hides a good part of the sky, which the light does not know.
	AO = open * 0.8;
	AO_LIGHT_AFFECT = 0.25;
}
