cbuffer GlobalParams: register(b0) {
    float4 gamma_ratios;
    float2 global_viewport_size;
    float grayscale_enhanced_contrast;
    float subpixel_enhanced_contrast;
    uint is_bgr;
    float depth_scale;
    uint2 global_pad;
};

cbuffer BatchParams: register(b1) {
    uint batch_start_index;
    uint3 batch_pad;
};

Texture2D<float4> t_sprite: register(t0);
SamplerState s_sprite: register(s0);

struct SubpixelSpriteFragmentOutput {
    float4 foreground : SV_Target0;
    float4 alpha : SV_Target1;
};

struct Bounds {
    float2 origin;
    float2 size;
};

struct Corners {
    float top_left;
    float top_right;
    float bottom_right;
    float bottom_left;
};

struct Edges {
    float top;
    float right;
    float bottom;
    float left;
};

struct Hsla {
    float h;
    float s;
    float l;
    float a;
};

struct LinearColorStop {
    Hsla color;
    float percentage;
};

struct Background {
    // 0u is Solid
    // 1u is LinearGradient
    // 2u is PatternSlash
    uint tag;
    // 0u is sRGB color
    // 1u is Oklab color
    uint color_space;
    Hsla solid;
    float gradient_angle_or_pattern_height;
    LinearColorStop colors[2];
    uint pad;
};

struct PreparedBackground {
    nointerpolation float4 color0: COLOR1;
    nointerpolation float4 color1: COLOR2;
    nointerpolation uint tag: TEXCOORD2;
};

struct AtlasTextureId {
    uint index;
    uint kind;
};

struct AtlasBounds {
    int2 origin;
    int2 size;
};

struct AtlasTile {
    AtlasTextureId texture_id;
    uint tile_id;
    uint padding;
    AtlasBounds bounds;
};

struct TransformationMatrix {
    float2x2 rotation_scale;
    float2 translation;
};

static const float M_PI_F = 3.141592653f;
static const float3 GRAYSCALE_FACTORS = float3(0.2126f, 0.7152f, 0.0722f);

static const uint SIMPLE_PRIMITIVE_FLAG = 1u << 31;

float4 to_device_position_impl(float2 position) {
    float2 device_position = position / global_viewport_size * float2(2.0, -2.0) + float2(-1.0, 1.0);
    return float4(device_position, 0., 1.);
}

float4 to_device_position(float2 unit_vertex, Bounds bounds) {
    float2 position = unit_vertex * bounds.size + bounds.origin;
    return to_device_position_impl(position);
}

float quad_depth(uint quad_id) {
    return saturate(float(quad_id + 1u) * depth_scale);
}

static const float4 CULLED_POSITION = float4(0.0, 0.0, 0.0, 1.0);

// Bloxkeep: a content mask (gpui's ContentMask): its bounds, and its soft top and bottom edges (MaskFade: the top
// edge and how far down from it things are whole, the bottom edge and how far up; a length of 0 is a hard edge).
struct ContentMask {
    Bounds bounds;
    float4 fade;
};

// How much of something shows at window row `y` under a mask's soft edges.
float mask_fade(float y, float4 fade) {
    float alpha = 1.;
    if (fade.y > 0.) {
        alpha *= saturate((y - fade.x) / fade.y);
    }
    if (fade.w > 0.) {
        alpha *= saturate((fade.z - y) / fade.w);
    }
    // (Eased: a straight ramp shows where it starts.)
    return alpha * alpha * (3. - 2. * alpha);
}

// Whether a mask has a soft edge (then nothing under it is opaque or simple).
bool has_fade(float4 fade) {
    return fade.y > 0. || fade.w > 0.;
}

float4 distance_from_clip_rect_impl(float2 position, Bounds clip_bounds) {
    float2 tl = position - clip_bounds.origin;
    float2 br = clip_bounds.origin + clip_bounds.size - position;
    return float4(tl.x, br.x, tl.y, br.y);
}

float4 distance_from_clip_rect_transformed(float2 unit_vertex, Bounds bounds, ContentMask mask, TransformationMatrix transformation) {
    float2 position = unit_vertex * bounds.size + bounds.origin;
    float2 transformed = mul(position, transformation.rotation_scale) + transformation.translation;
    return distance_from_clip_rect_impl(transformed, mask.bounds);
}

struct ClippedVertex {
    float2 position;
    // The corner as a fraction of the original bounds.
    float2 unit_vertex;
};

ClippedVertex clip_to_mask(float2 unit_vertex, Bounds bounds, ContentMask content_mask) {
    Bounds mask = content_mask.bounds;
    float2 origin = max(bounds.origin, mask.origin);
    float2 corner = min(bounds.origin + bounds.size, mask.origin + mask.size);
    float2 size = max(corner - origin, float2(0.0, 0.0));

    ClippedVertex result;
    result.position = origin + unit_vertex * size;
    result.unit_vertex = (result.position - bounds.origin) / bounds.size;
    return result;
}

// Convert linear RGB to sRGB
float3 linear_to_srgb(float3 color) {
    return pow(color, float3(1.0 / 2.2, 1.0 / 2.2, 1.0 / 2.2));
}

// Convert sRGB to linear RGB
float3 srgb_to_linear(float3 color) {
    return pow(color, float3(2.2, 2.2, 2.2));
}

/// Hsla to sRGB conversion.
float4 hsla_to_rgba(Hsla hsla) {
    float h = hsla.h * 6.0; // Now, it's an angle but scaled in [0, 6) range
    float s = hsla.s;
    float l = hsla.l;
    float a = hsla.a;

    float c = (1.0 - abs(2.0 * l - 1.0)) * s;
    float x = c * (1.0 - abs(fmod(h, 2.0) - 1.0));
    float m = l - c / 2.0;

    float r = 0.0;
    float g = 0.0;
    float b = 0.0;

    if (h >= 0.0 && h < 1.0) {
        r = c;
        g = x;
        b = 0.0;
    } else if (h >= 1.0 && h < 2.0) {
        r = x;
        g = c;
        b = 0.0;
    } else if (h >= 2.0 && h < 3.0) {
        r = 0.0;
        g = c;
        b = x;
    } else if (h >= 3.0 && h < 4.0) {
        r = 0.0;
        g = x;
        b = c;
    } else if (h >= 4.0 && h < 5.0) {
        r = x;
        g = 0.0;
        b = c;
    } else {
        r = c;
        g = 0.0;
        b = x;
    }

    float4 rgba;
    rgba.x = (r + m);
    rgba.y = (g + m);
    rgba.z = (b + m);
    rgba.w = a;
    return rgba;
}

// Converts a sRGB color to the Oklab color space.
// Reference: https://bottosson.github.io/posts/oklab/#converting-from-linear-srgb-to-oklab
float4 srgb_to_oklab(float4 color) {
    // Convert non-linear sRGB to linear sRGB
    color = float4(srgb_to_linear(color.rgb), color.a);

    float l = 0.4122214708 * color.r + 0.5363325363 * color.g + 0.0514459929 * color.b;
    float m = 0.2119034982 * color.r + 0.6806995451 * color.g + 0.1073969566 * color.b;
    float s = 0.0883024619 * color.r + 0.2817188376 * color.g + 0.6299787005 * color.b;

    float l_ = pow(l, 1.0/3.0);
    float m_ = pow(m, 1.0/3.0);
    float s_ = pow(s, 1.0/3.0);

    return float4(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
        color.a
    );
}

// Converts an Oklab color to the sRGB color space.
float4 oklab_to_srgb(float4 color) {
    float l_ = color.r + 0.3963377774 * color.g + 0.2158037573 * color.b;
    float m_ = color.r - 0.1055613458 * color.g - 0.0638541728 * color.b;
    float s_ = color.r - 0.0894841775 * color.g - 1.2914855480 * color.b;

    float l = l_ * l_ * l_;
    float m = m_ * m_ * m_;
    float s = s_ * s_ * s_;

    float3 linear_rgb = float3(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
    );

    // Convert linear sRGB to non-linear sRGB
    return float4(linear_to_srgb(linear_rgb), color.a);
}

float4 over(float4 below, float4 above) {
    float alpha = above.a + below.a * (1.0 - above.a);
    float3 premultiplied = above.rgb * above.a + below.rgb * below.a * (1.0 - above.a);
    return float4(premultiplied / (alpha == 0.0 ? 1.0 : alpha), alpha);
}

float2 to_tile_position(float2 unit_vertex, AtlasTile tile) {
    float2 atlas_size;
    t_sprite.GetDimensions(atlas_size.x, atlas_size.y);
    return (float2(tile.bounds.origin) + unit_vertex * float2(tile.bounds.size)) / atlas_size;
}

// Selects corner radius based on quadrant.
float pick_corner_radius(float2 center_to_point, Corners corner_radii) {
    if (center_to_point.x < 0.) {
        if (center_to_point.y < 0.) {
            return corner_radii.top_left;
        } else {
            return corner_radii.bottom_left;
        }
    } else {
        if (center_to_point.y < 0.) {
            return corner_radii.top_right;
        } else {
            return corner_radii.bottom_right;
        }
    }
}

float4 to_device_position_transformed(float2 unit_vertex, Bounds bounds,
                                      TransformationMatrix transformation) {
    float2 position = unit_vertex * bounds.size + bounds.origin;
    float2 transformed = mul(position, transformation.rotation_scale) + transformation.translation;
    float2 device_position = transformed / global_viewport_size * float2(2.0, -2.0) + float2(-1.0, 1.0);
    return float4(device_position, 0.0, 1.0);
}

// Implementation of quad signed distance field
float quad_sdf_impl(float2 corner_center_to_point, float corner_radius) {
    if (corner_radius == 0.0) {
        // Fast path for unrounded corners
        return max(corner_center_to_point.x, corner_center_to_point.y);
    } else {
        // Signed distance of the point from a quad that is inset by corner_radius
        // It is negative inside this quad, and positive outside
        float signed_distance_to_inset_quad =
            // 0 inside the inset quad, and positive outside
            length(max(float2(0.0, 0.0), corner_center_to_point)) +
            // 0 outside the inset quad, and negative inside
            min(0.0, max(corner_center_to_point.x, corner_center_to_point.y));

        return signed_distance_to_inset_quad - corner_radius;
    }
}

float quad_sdf(float2 pt, Bounds bounds, Corners corner_radii) {
    float2 half_size = bounds.size / 2.;
    float2 center = bounds.origin + half_size;
    float2 center_to_point = pt - center;
    float corner_radius = pick_corner_radius(center_to_point, corner_radii);
    float2 corner_to_point = abs(center_to_point) - half_size;
    float2 corner_center_to_point = corner_to_point + corner_radius;
    return quad_sdf_impl(corner_center_to_point, corner_radius);
}

PreparedBackground prepare_background(Background background) {
    PreparedBackground output;
    output.tag = background.tag;
    output.color1 = float4(0.0, 0.0, 0.0, 0.0);

    if (background.tag == 1) {
        output.color0 = hsla_to_rgba(background.colors[0].color);
        output.color1 = hsla_to_rgba(background.colors[1].color);
        // Interpolating in Oklab means converting the endpoints once rather
        // than at every stop evaluation.
        if (background.color_space == 1) {
            output.color0 = srgb_to_oklab(output.color0);
            output.color1 = srgb_to_oklab(output.color1);
        }
    } else {
        output.color0 = hsla_to_rgba(background.solid);
    }

    return output;
}

// Ordered (Bayer 4x4) dither threshold, remapped to [-1, +1].
float dither_offset(float2 position) {
    uint2 cell = uint2(position) & 3u;
    uint z = cell.x ^ cell.y;
    uint threshold = ((z & 1u) << 3)
        | ((cell.y & 1u) << 2)
        | (z & 2u)
        | ((cell.y & 2u) >> 1);
    return (float(threshold) + 0.5) * (1.0 / 8.0) - 1.0;
}

float4 background_color(PreparedBackground prepared, Background background, Bounds bounds,
                        float2 position) {
    float4 color = prepared.color0;
    if (prepared.tag == 0u) {
        return color;
    }

    switch (prepared.tag) {
        case 1: {
            // -90 degrees to match the CSS gradient angle.
            float radians = (fmod(background.gradient_angle_or_pattern_height, 360.0) - 90.0)
                * (M_PI_F / 180.0);
            float2 direction = float2(cos(radians), sin(radians));

            // Expand the short side to be the same as the long side
            if (bounds.size.x > bounds.size.y) {
                direction.y *= bounds.size.y / bounds.size.x;
            } else {
                direction.x *= bounds.size.x / bounds.size.y;
            }

            float extent = abs(direction.x) > abs(direction.y)
                ? bounds.size.x
                : bounds.size.y;
            float direction_length = length(direction);
            float span = background.colors[1].percentage - background.colors[0].percentage;
            // The half-extent term is exactly half of `extent`, so the
            // position-independent part reduces to this.
            float offset = 0.5 - background.colors[0].percentage;

            // t = dot(position - center, gradient.xy) + gradient.z
            float3 gradient = float3(0.0, 0.0, 0.0);
            if (direction_length != 0.0 && extent != 0.0) {
                if (span == 0.0) {
                    const float STEP = 1e30;
                    gradient = float3(direction / (direction_length * extent) * STEP, offset * STEP);
                } else {
                    gradient = float3(direction / (direction_length * extent * span), offset / span);
                }
            }
            float2 center = bounds.origin + bounds.size * 0.5;
            float t = saturate(dot(position - center, gradient.xy) + gradient.z);
            color = lerp(prepared.color0, prepared.color1, t);
            if (background.color_space == 1) {
                color = oklab_to_srgb(color);
            }

            // Dither to reduce banding in gradients (especially dark/alpha).
            float dither = dither_offset(position);
            color.rgb += dither * 1.0 / 255.0;
            color.a   += dither * 1.5 / 255.0;
            break;
        }
        case 2: {
            float pattern_height_encoded = background.gradient_angle_or_pattern_height;
            float pattern_width = (pattern_height_encoded / 65535.0) / 255.0;
            float pattern_interval = fmod(pattern_height_encoded, 65535.0) / 255.0;
            float pattern_height = pattern_width + pattern_interval;
            // Only the rotated x coordinate is used, and a row-vector multiply
            // by the rotation reduces it to dot(v, float2(cos a, sin a)).
            float stripe_angle = M_PI_F / 4.0;
            float2 stripe_direction = float2(cos(stripe_angle), sin(stripe_angle));
            float pattern_period = pattern_height * sin(stripe_angle);
            float threshold = pattern_period * (pattern_width / pattern_height) / 2.0;
            float pattern = fmod(dot(position - bounds.origin, stripe_direction), pattern_period);
            float distance = min(pattern, pattern_period - pattern) - threshold;
            color.a *= saturate(0.5 - distance);
            break;
        }
        case 3: {
            // checkerboard
            float cell_size = background.gradient_angle_or_pattern_height;
            float2 relative_position = position - bounds.origin;
            float x_index = floor(relative_position.x / cell_size);
            float y_index = floor(relative_position.y / cell_size);
            color.a *= saturate((x_index + y_index) % 2.0);
            break;
        }
    }

    return color;
}

// Returns the dash velocity of a corner given the dash velocity of the two
// sides, by returning the slower velocity (larger dashes).
//
// Since 0 is used for dash velocity when the border width is 0 (instead of
// +inf), this returns the other dash velocity in that case.
//
// An alternative to this might be to appropriately interpolate the dash
// velocity around the corner, but that seems overcomplicated.
float corner_dash_velocity(float dv1, float dv2) {
    if (dv1 == 0.0) {
        return dv2;
    } else if (dv2 == 0.0) {
        return dv1;
    } else {
        return min(dv1, dv2);
    }
}

// Returns alpha used to render antialiased dashes.
// `t` is within the dash when `fmod(t, period) < length`.
float dash_alpha(
    float t, float period, float length, float dash_velocity,
    float antialias_threshold
) {
    float half_period = period / 2.0;
    float half_length = length / 2.0;
    // Value in [-half_period, half_period]
    // The dash is in [-half_length, half_length]
    float centered = fmod(t + half_period - half_length, period) - half_period;
    // Signed distance for the dash, negative values are inside the dash
    float signed_distance = abs(centered) - half_length;
    // Antialiased alpha based on the signed distance
    return saturate(antialias_threshold - signed_distance / dash_velocity);
}

// This approximates distance to the nearest point to a quarter ellipse in a way
// that is sufficient for anti-aliasing when the ellipse is not very eccentric.
// The components of `point` are expected to be positive.
//
// Negative on the outside and positive on the inside.
float quarter_ellipse_sdf(float2 pt, float2 radii) {
    // Scale the space to treat the ellipse like a unit circle
    float2 circle_vec = pt / radii;
    float unit_circle_sdf = length(circle_vec) - 1.0;
    // Approximate up-scaling of the length by using the average of the radii.
    //
    // TODO: A better solution would be to use the gradient of the implicit
    // function for an ellipse to approximate a scaling factor.
    return unit_circle_sdf * (radii.x + radii.y) * -0.5;
}

/*
**
**              Quads
**
*/

struct Quad {
    uint order;
    uint border_style;
    Bounds bounds;
    ContentMask content_mask;
    Background background;
    Hsla border_color;
    Corners corner_radii;
    Edges border_widths;
};

bool has_rounded_corners(Corners corner_radii) {
    return corner_radii.top_left != 0.0
        || corner_radii.top_right != 0.0
        || corner_radii.bottom_right != 0.0
        || corner_radii.bottom_left != 0.0;
}

bool has_border(Edges border_widths) {
    return border_widths.top != 0.0
        || border_widths.right != 0.0
        || border_widths.bottom != 0.0
        || border_widths.left != 0.0;
}

bool is_shaped(Quad quad) {
    return has_rounded_corners(quad.corner_radii) || has_border(quad.border_widths);
}

struct QuadFragmentInput {
    nointerpolation uint quad_id: TEXCOORD0;
    float4 position: SV_Position;
    nointerpolation float4 border_color: COLOR0;
    PreparedBackground background;
};

// Opaque rectangles are drawn by the opaque pass instead of the quad pass.
bool is_opaque_rectangle(Quad quad) {
    return quad.background.tag == 0u
        && !has_fade(quad.content_mask.fade)
        && quad.background.solid.a >= 1.0
        && !has_rounded_corners(quad.corner_radii)
        && !has_border(quad.border_widths);
}

StructuredBuffer<Quad> quads: register(t1);

QuadFragmentInput quad_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    uint quad_id = batch_start_index + instance_id;
    Quad quad = quads[quad_id];

    if (is_opaque_rectangle(quad)) {
        QuadFragmentInput culled = (QuadFragmentInput)0;
        culled.position = CULLED_POSITION;
        return culled;
    }

    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    ClippedVertex vertex = clip_to_mask(unit_vertex, quad.bounds, quad.content_mask);
    float4 device_position = to_device_position_impl(vertex.position);

    float4 border_color = hsla_to_rgba(quad.border_color);

    QuadFragmentInput output;
    output.position = device_position;
    output.position.z = quad_depth(quad_id);
    output.border_color = border_color;
    bool simple = !is_shaped(quad) && quad.background.tag == 0u && !has_fade(quad.content_mask.fade);
    output.quad_id = quad_id | (simple ? SIMPLE_PRIMITIVE_FLAG : 0u);
    output.background = prepare_background(quad.background);
    return output;
}

float4 quad_fragment(QuadFragmentInput input): SV_Target {
    if ((input.quad_id & SIMPLE_PRIMITIVE_FLAG) != 0u) {
        return input.background.color0;
    }

    Quad quad = quads[input.quad_id];
    float4 background =
        background_color(input.background, quad.background, quad.bounds, input.position.xy);
    bool unrounded = !has_rounded_corners(quad.corner_radii);

    float2 size = quad.bounds.size;
    float2 half_size = size / 2.;
    float2 the_point = input.position.xy - quad.bounds.origin;
    float2 center_to_point = the_point - half_size;

    // Signed distance field threshold for inclusion of pixels. 0.5 is the
    // minimum distance between the center of the pixel and the edge.
    const float antialias_threshold = 0.5;

    // Radius of the nearest corner
    float corner_radius = pick_corner_radius(center_to_point, quad.corner_radii);

    float2 border = float2(
        center_to_point.x < 0.0 ? quad.border_widths.left : quad.border_widths.right,
        center_to_point.y < 0.0 ? quad.border_widths.top : quad.border_widths.bottom
    );

    // 0-width borders are reduced so that `inner_sdf >= antialias_threshold`.
    // The purpose of this is to not draw antialiasing pixels in this case.
    float2 reduced_border = float2(
        border.x == 0.0 ? -antialias_threshold : border.x,
        border.y == 0.0 ? -antialias_threshold : border.y
    );

    // Vector from the corner of the quad bounds to the point, after mirroring
    // the point into the bottom right quadrant. Both components are <= 0.
    float2 corner_to_point = abs(center_to_point) - half_size;

    // Vector from the point to the center of the rounded corner's circle, also
    // mirrored into bottom right quadrant.
    float2 corner_center_to_point = corner_to_point + corner_radius;

    // Whether the nearest point on the border is rounded
    bool is_near_rounded_corner =
        corner_center_to_point.x >= 0.0 &&
        corner_center_to_point.y >= 0.0;

    // Vector from straight border inner corner to point.
    //
    // 0-width borders are turned into width -1 so that inner_sdf is > 1.0 near
    // the border. Without this, antialiasing pixels would be drawn.
    float2 straight_border_inner_corner_to_point = corner_to_point + reduced_border;

    // Whether the point is beyond the inner edge of the straight border
    bool is_beyond_inner_straight_border =
        straight_border_inner_corner_to_point.x > 0.0 ||
        straight_border_inner_corner_to_point.y > 0.0;

    // Whether the point is far enough inside the quad, such that the pixels are
    // not affected by the straight border.
    bool is_within_inner_straight_border =
        straight_border_inner_corner_to_point.x < -antialias_threshold &&
        straight_border_inner_corner_to_point.y < -antialias_threshold;

    // Fast path for points that must be part of the background
    if (is_within_inner_straight_border && !is_near_rounded_corner) {
        return background * float4(1.0, 1.0, 1.0, mask_fade(input.position.y, quad.content_mask.fade));
    }

    // Signed distance of the point to the outside edge of the quad's border
    float outer_sdf = quad_sdf_impl(corner_center_to_point, corner_radius);

    // Approximate signed distance of the point to the inside edge of the quad's
    // border. It is negative outside this edge (within the border), and
    // positive inside.
    //
    // This is not always an accurate signed distance:
    // * The rounded portions with varying border width use an approximation of
    //   nearest-point-on-ellipse.
    // * When it is quickly known to be outside the edge, -1.0 is used.
    float inner_sdf = 0.0;
    if (corner_center_to_point.x <= 0.0 || corner_center_to_point.y <= 0.0) {
        // Fast paths for straight borders
        inner_sdf = -max(straight_border_inner_corner_to_point.x,
                        straight_border_inner_corner_to_point.y);
    } else if (is_beyond_inner_straight_border) {
        // Fast path for points that must be outside the inner edge
        inner_sdf = -1.0;
    } else if (reduced_border.x == reduced_border.y) {
        // Fast path for circular inner edge.
        inner_sdf = -(outer_sdf + reduced_border.x);
    } else {
        float2 ellipse_radii = max(float2(0.0, 0.0), float2(corner_radius, corner_radius) - reduced_border);
        inner_sdf = quarter_ellipse_sdf(corner_center_to_point, ellipse_radii);
    }

    // Negative when inside the border
    float border_sdf = max(inner_sdf, outer_sdf);

    float4 color = background;
    if (border_sdf < antialias_threshold) {
        float4 border_color = input.border_color;
        // Dashed border logic when border_style == 1
        if (quad.border_style == 1) {
            // Position along the perimeter in "dash space", where each dash
            // period has length 1
            float t = 0.0;

            // Total number of dash periods, so that the dash spacing can be
            // adjusted to evenly divide it
            float max_t = 0.0;

            // Border width is proportional to dash size. This is the behavior
            // used by browsers, but also avoids dashes from different segments
            // overlapping when dash size is smaller than the border width.
            //
            // Dash pattern: (2 * border width) dash, (1 * border width) gap
            const float dash_length_per_width = 2.0;
            const float dash_gap_per_width = 1.0;
            const float dash_period_per_width = dash_length_per_width + dash_gap_per_width;

            // Since the dash size is determined by border width, the density of
            // dashes varies. Multiplying a pixel distance by this returns a
            // position in dash space - it has units (dash period / pixels). So
            // a dash velocity of (1 / 10) is 1 dash every 10 pixels.
            float dash_velocity = 0.0;

            // Dividing this by the border width gives the dash velocity
            const float dv_numerator = 1.0 / dash_period_per_width;

            if (unrounded) {
                // When corners aren't rounded, the dashes are separately laid
                // out on each straight line, rather than around the whole
                // perimeter. This way each line starts and ends with a dash.
                bool is_horizontal = corner_center_to_point.x < corner_center_to_point.y;
                // Choosing the right border width for dashed borders.
                // TODO: A better solution exists taking a look at the whole file.
                // this does not fix single dashed borders at the corners
                float2 dashed_border = float2(
                    max(quad.border_widths.bottom, quad.border_widths.top),
                    max(quad.border_widths.right, quad.border_widths.left)
                );
                float border_width = is_horizontal ? dashed_border.x : dashed_border.y;
                dash_velocity = dv_numerator / border_width;
                t = is_horizontal ? the_point.x : the_point.y;
                t *= dash_velocity;
                max_t = is_horizontal ? size.x : size.y;
                max_t *= dash_velocity;
            } else {
                // When corners are rounded, the dashes are laid out clockwise
                // around the whole perimeter.

                float r_tr = quad.corner_radii.top_right;
                float r_br = quad.corner_radii.bottom_right;
                float r_bl = quad.corner_radii.bottom_left;
                float r_tl = quad.corner_radii.top_left;

                float w_t = quad.border_widths.top;
                float w_r = quad.border_widths.right;
                float w_b = quad.border_widths.bottom;
                float w_l = quad.border_widths.left;

                // Straight side dash velocities
                float dv_t = w_t <= 0.0 ? 0.0 : dv_numerator / w_t;
                float dv_r = w_r <= 0.0 ? 0.0 : dv_numerator / w_r;
                float dv_b = w_b <= 0.0 ? 0.0 : dv_numerator / w_b;
                float dv_l = w_l <= 0.0 ? 0.0 : dv_numerator / w_l;

                // Straight side lengths in dash space
                float s_t = (size.x - r_tl - r_tr) * dv_t;
                float s_r = (size.y - r_tr - r_br) * dv_r;
                float s_b = (size.x - r_br - r_bl) * dv_b;
                float s_l = (size.y - r_bl - r_tl) * dv_l;

                float corner_dash_velocity_tr = corner_dash_velocity(dv_t, dv_r);
                float corner_dash_velocity_br = corner_dash_velocity(dv_b, dv_r);
                float corner_dash_velocity_bl = corner_dash_velocity(dv_b, dv_l);
                float corner_dash_velocity_tl = corner_dash_velocity(dv_t, dv_l);

                // Corner lengths in dash space
                float c_tr = r_tr * (M_PI_F / 2.0) * corner_dash_velocity_tr;
                float c_br = r_br * (M_PI_F / 2.0) * corner_dash_velocity_br;
                float c_bl = r_bl * (M_PI_F / 2.0) * corner_dash_velocity_bl;
                float c_tl = r_tl * (M_PI_F / 2.0) * corner_dash_velocity_tl;

                // Cumulative dash space upto each segment
                float upto_tr = s_t;
                float upto_r = upto_tr + c_tr;
                float upto_br = upto_r + s_r;
                float upto_b = upto_br + c_br;
                float upto_bl = upto_b + s_b;
                float upto_l = upto_bl + c_bl;
                float upto_tl = upto_l + s_l;
                max_t = upto_tl + c_tl;

                if (is_near_rounded_corner) {
                    float radians = atan2(corner_center_to_point.y, corner_center_to_point.x);
                    float corner_t = radians * corner_radius;

                    if (center_to_point.x >= 0.0) {
                        if (center_to_point.y < 0.0) {
                            dash_velocity = corner_dash_velocity_tr;
                            // Subtracted because radians is pi/2 to 0 when
                            // going clockwise around the top right corner,
                            // since the y axis has been flipped
                            t = upto_r - corner_t * dash_velocity;
                        } else {
                            dash_velocity = corner_dash_velocity_br;
                            // Added because radians is 0 to pi/2 when going
                            // clockwise around the bottom-right corner
                            t = upto_br + corner_t * dash_velocity;
                        }
                    } else {
                        if (center_to_point.y >= 0.0) {
                            dash_velocity = corner_dash_velocity_bl;
                            // Subtracted because radians is pi/1 to 0 when
                            // going clockwise around the bottom-left corner,
                            // since the x axis has been flipped
                            t = upto_l - corner_t * dash_velocity;
                        } else {
                            dash_velocity = corner_dash_velocity_tl;
                            // Added because radians is 0 to pi/2 when going
                            // clockwise around the top-left corner, since both
                            // axis were flipped
                            t = upto_tl + corner_t * dash_velocity;
                        }
                    }
                } else {
                    // Straight borders
                    bool is_horizontal = corner_center_to_point.x < corner_center_to_point.y;
                    if (is_horizontal) {
                        if (center_to_point.y < 0.0) {
                            dash_velocity = dv_t;
                            t = (the_point.x - r_tl) * dash_velocity;
                        } else {
                            dash_velocity = dv_b;
                            t = upto_bl - (the_point.x - r_bl) * dash_velocity;
                        }
                    } else {
                        if (center_to_point.x < 0.0) {
                            dash_velocity = dv_l;
                            t = upto_tl - (the_point.y - r_tl) * dash_velocity;
                        } else {
                            dash_velocity = dv_r;
                            t = upto_r + (the_point.y - r_tr) * dash_velocity;
                        }
                    }
                }
            }
            float dash_length = dash_length_per_width / dash_period_per_width;
            float desired_dash_gap = dash_gap_per_width / dash_period_per_width;

            // Straight borders should start and end with a dash, so max_t is
            // reduced to cause this.
            max_t -= unrounded ? dash_length : 0.0;
            if (max_t >= 1.0) {
                // Adjust dash gap to evenly divide max_t
                float dash_count = floor(max_t);
                float dash_period = max_t / dash_count;
                border_color.a *= dash_alpha(t, dash_period, dash_length, dash_velocity, antialias_threshold);
            } else if (unrounded) {
                // When there isn't enough space for the full gap between the
                // two start / end dashes of a straight border, reduce gap to
                // make them fit.
                float dash_gap = max_t - dash_length;
                if (dash_gap > 0.0) {
                    float dash_period = dash_length + dash_gap;
                    border_color.a *= dash_alpha(t, dash_period, dash_length, dash_velocity, antialias_threshold);
                }
            }
        }

        border_color.a *= saturate(antialias_threshold - inner_sdf);
        color = over(background, border_color);
    }

    return color * float4(1.0, 1.0, 1.0, saturate(antialias_threshold - outer_sdf) * mask_fade(input.position.y, quad.content_mask.fade));
}

/*
**
**              Opaque quads
**
*/

struct OpaqueQuadFragmentInput {
    float4 position: SV_Position;
    nointerpolation float4 color: COLOR0;
};

OpaqueQuadFragmentInput opaque_quad_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    uint quad_id = batch_start_index - instance_id;
    Quad quad = quads[quad_id];

    OpaqueQuadFragmentInput output;
    if (!is_opaque_rectangle(quad)) {
        output.position = CULLED_POSITION;
        output.color = float4(0.0, 0.0, 0.0, 0.0);
        return output;
    }

    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    ClippedVertex vertex = clip_to_mask(unit_vertex, quad.bounds, quad.content_mask);

    output.position = to_device_position_impl(vertex.position);
    output.position.z = quad_depth(quad_id);
    output.color = hsla_to_rgba(quad.background.solid);
    return output;
}

float4 opaque_quad_fragment(OpaqueQuadFragmentInput input): SV_Target {
    return input.color;
}

/*
**
**              Shadows
**
*/

struct Shadow {
    uint order;
    float blur_radius;
    Bounds bounds;
    Corners corner_radii;
    ContentMask content_mask;
    Hsla color;
    Bounds shape_bounds;
    Corners shape_corner_radii;
    uint inset;
    uint pad; // align to 8 bytes
};

struct PreparedBlurredRoundedRect {
    nointerpolation float4 shape: TEXCOORD1;
    nointerpolation float4 r1: TEXCOORD2;
    nointerpolation float4 exponent: TEXCOORD3;
    nointerpolation float4 scale: TEXCOORD4;
};

struct ShadowFragmentInput {
    nointerpolation uint shadow_id: TEXCOORD0;
    float4 position: SV_Position;
    nointerpolation float4 color: COLOR;
    PreparedBlurredRoundedRect blur;
};

StructuredBuffer<Shadow> shadows: register(t1);

float erf7(float x) {
    x = clamp(x, -10., 10.) * (2. / sqrt(M_PI_F));
    float xx = x * x;
    x = x + (0.24295 + (0.03395 + 0.0104 * xx) * xx) * (x * xx);
    return x / sqrt(1. + x * x);
}

// Raph Levien's blurred rounded rectangle approximation, whose blur s is sigma * sqrt(2):
// https://raphlinus.github.io/graphics/2020/04/21/blurred-rounded-rects.html
PreparedBlurredRoundedRect prepare_blurred_rounded_rect(float2 size, Corners corner_radii, float sigma) {
    float s = max(sigma * sqrt(2.), 1e-6);
    float s_inv = 1. / s;
    float min_edge = min(size.x, size.y);
    float r_max = 0.5 * min_edge;
    float4 radii = float4(corner_radii.top_left, corner_radii.top_right,
                          corner_radii.bottom_right, corner_radii.bottom_left);
    float4 r0 = min(sqrt(radii * radii + 1.15 * 1.15 * s * s), r_max);
    float4 r1 = min(sqrt(radii * radii + 4. * s * s), r_max);

    float2 half_extent = 0.5 * s_inv * size;
    float delta = 1.25 * s * (exp(-half_extent.x * half_extent.x) - exp(-half_extent.y * half_extent.y));
    float2 adjusted_size = float2(size.x + min(delta, 0.), size.y - max(delta, 0.));
    float4 peak = s_inv * 0.5 * (max(adjusted_size.x, adjusted_size.y) - 0.5 * radii);

    PreparedBlurredRoundedRect output;
    output.shape = float4(0.5 * adjusted_size, s_inv, min_edge);
    output.r1 = r1;
    output.exponent = 2. * r1 / r0;
    output.scale = 0.5 * float4(erf7(peak.x), erf7(peak.y), erf7(peak.z), erf7(peak.w));
    return output;
}

float pick_corner(float2 center_to_point, float4 values) {
    Corners corners = { values.x, values.y, values.z, values.w };
    return pick_corner_radius(center_to_point, corners);
}

float blurred_rounded_rect(float2 center_to_point, PreparedBlurredRoundedRect prepared) {
    float r1 = pick_corner(center_to_point, prepared.r1);
    float exponent = pick_corner(center_to_point, prepared.exponent);
    float scale = pick_corner(center_to_point, prepared.scale);
    float s_inv = prepared.shape.z;
    float min_edge = prepared.shape.w;

    float2 p0 = abs(center_to_point) - (prepared.shape.xy - r1);
    float2 p1 = max(p0, 0.);
    float d_pos;
    [branch] if (p1.x > 0. && p1.y > 0.) {
        d_pos = pow(pow(p1.x, exponent) + pow(p1.y, exponent), 1. / exponent);
    } else {
        d_pos = p1.x + p1.y;
    }

    float d_neg = min(max(p0.x, p0.y), 0.);
    float d = d_pos + d_neg - r1;
    return scale * (erf7(s_inv * (min_edge + d)) - erf7(s_inv * d));
}

ShadowFragmentInput shadow_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint shadow_id = batch_start_index + instance_id;
    Shadow shadow = shadows[shadow_id];

    ClippedVertex vertex = clip_to_mask(unit_vertex, shadow.bounds, shadow.content_mask);
    float4 device_position = to_device_position_impl(vertex.position);
    float4 color = hsla_to_rgba(shadow.color);

    ShadowFragmentInput output;
    output.position = device_position;
    output.color = color;
    output.shadow_id = shadow_id;
    output.blur = prepare_blurred_rounded_rect(shadow.shape_bounds.size, shadow.shape_corner_radii, shadow.blur_radius);

    return output;
}

float4 shadow_fragment(ShadowFragmentInput input): SV_TARGET {
    Shadow shadow = shadows[input.shadow_id];

    float alpha;
    if (shadow.blur_radius == 0.) {
        float distance = quad_sdf(input.position.xy, shadow.shape_bounds, shadow.shape_corner_radii);
        alpha = saturate(0.5 - distance);
    } else {
        float2 center = shadow.shape_bounds.origin + shadow.shape_bounds.size / 2.;
        alpha = blurred_rounded_rect(input.position.xy - center, input.blur);
    }

    // Bloxkeep: inset 2 is an outer shadow painted in a rounded box (with_rounded_content_mask), the box in bounds
    // and corner_radii: cut to its rounded corners as everything else in it is.
    if (shadow.inset == 2u) {
        alpha *= saturate(0.5 - quad_sdf(input.position.xy, shadow.bounds, shadow.corner_radii));
    }
    if (shadow.inset == 1u) {
        // The inset shadow is the complement of the (blurred) hole rect, clipped to the element.
        // `saturate(0.5 - d)` gives a 1-pixel antialiased edge: d <= -0.5 -> 1, d >= 0.5 -> 0.
        alpha = 1.0 - alpha;
        float element_distance = quad_sdf(input.position.xy, shadow.bounds, shadow.corner_radii);
        alpha *= saturate(0.5 - element_distance);
    }

    return input.color * float4(1., 1., 1., alpha * mask_fade(input.position.y, shadow.content_mask.fade));
}

/*
**
**              Path Tiles
**
*/

struct PathCurve {
    float2 p0;
    float2 p1;
    float2 a;
    float2 b;
    float sign;
    uint pad;
};

struct PathTile {
    uint paint;
    uint curve_start;
    uint curve_count;
    int backdrop;
    float2 top_left;
    float2 bottom_right;
    float2 reference;
    float2 curves_top_left;
    float2 curves_bottom_right;
};

struct PathPaint {
    Bounds bounds;
    ContentMask content_mask;
    Background color;
    uint even_odd;
    uint pad;
};

StructuredBuffer<PathTile> path_tiles: register(t1);
StructuredBuffer<PathCurve> path_curves: register(t2);
StructuredBuffer<PathPaint> path_paints: register(t3);

struct PathTileFragmentInput {
    float4 position: SV_Position;
    nointerpolation uint tile_id: TEXCOORD0;
    nointerpolation float4 curve_box: TEXCOORD1;
    PreparedBackground background;
};

PathTileFragmentInput path_tile_vertex(uint vertex_id: SV_VertexID, uint tile_id: SV_InstanceID) {
    uint tile_index = batch_start_index + tile_id;
    PathTile tile = path_tiles[tile_index];
    PathPaint paint = path_paints[tile.paint];

    // Neighboring tiles store their shared edge as the same number, so clipping each corner on its
    // own gives them bit-identical edges, which the rasterizer neither overlaps nor leaves gaps
    // between. Interpolating from an origin and a size would not.
    float2 mask_top_left = paint.content_mask.bounds.origin;
    float2 mask_bottom_right = paint.content_mask.bounds.origin + paint.content_mask.bounds.size;
    float2 top_left = clamp(tile.top_left, mask_top_left, mask_bottom_right);
    float2 bottom_right = clamp(tile.bottom_right, top_left, mask_bottom_right);
    float2 position = float2(
        (vertex_id & 1u) != 0u ? bottom_right.x : top_left.x,
        (vertex_id & 2u) != 0u ? bottom_right.y : top_left.y);

    PathTileFragmentInput output;
    output.position = to_device_position_impl(position);
    output.tile_id = tile_index;
    output.curve_box = float4(tile.curves_top_left, tile.curves_bottom_right);
    output.background = prepare_background(paint.color);
    return output;
}

// Solves a*t^2 + b*t + c = 0 for the root in [0, 1] on a monotone piece.
float monotone_quadratic_root(float a, float b, float c, float direction) {
    float discriminant = max(b * b - 4.0 * a * c, 0.0);
    float denominator = b + direction * sqrt(discriminant);
    if (denominator == 0.0) {
        return 0.0;
    }
    return saturate(-2.0 * c / denominator);
}

// Coverage estimate adapted from https://github.com/EricLengyel/Slug/blob/be3c13eb7d63f9e8aa5c583e42d92c374cb91d98/SlugPixelShader.hlsl
// Copyright (c) 2017 Eric Lengyel.
// Licensed under the MIT license.

// Accumulates the curve's winding along the pixel's leftward and upward rays. Like Slug, a crossing
// within half a pixel of the center counts fractionally.
void add_curve_winding(PathCurve curve, float2 center, inout float2 winding, inout float2 weight) {
    float min_x = min(curve.p0.x, curve.p1.x);
    float max_x = max(curve.p0.x, curve.p1.x);

    [branch]
    if (curve.p0.y <= center.y && center.y < curve.p1.y) {
        [branch]
        if (max_x <= center.x - 0.5) {
            winding.x += curve.sign;
        } else {
            float t = monotone_quadratic_root(curve.a.y, curve.b.y, curve.p0.y - center.y, 1.0);
            float x = (curve.a.x * t + curve.b.x) * t + curve.p0.x;
            float distance = center.x - x;
            winding.x += curve.sign * saturate(distance + 0.5);
            weight.x = max(weight.x, saturate(1.0 - 2.0 * abs(distance)));
        }
    }

    [branch]
    if (min_x <= center.x && center.x < max_x) {
        float direction = curve.p1.x > curve.p0.x ? 1.0 : -1.0;
        [branch]
        if (curve.p1.y <= center.y - 0.5) {
            winding.y -= curve.sign * direction;
        } else if (curve.p0.y < center.y + 0.5) {
            float t = monotone_quadratic_root(curve.a.x, curve.b.x, curve.p0.x - center.x, direction);
            float y = (curve.a.y * t + curve.b.y) * t + curve.p0.y;
            float distance = center.y - y;
            winding.y -= curve.sign * direction * saturate(distance + 0.5);
            weight.y = max(weight.y, saturate(1.0 - 2.0 * abs(distance)));
        }
    }
}

// The backdrop gives the unlisted curves' winding along a leftward ray from the tile's reference
// corner. We need it at the current pixel, along both leftward and upward rays. Because paths are
// closed, chains of unlisted curves can only begin or end where a listed curve does. So, we can
// compute the winding at the current pixel by correcting the backdrop for each listed endpoint
// between its ray and the pixel.
void correct_for_endpoint(float2 endpoint, float step, float2 reference, float2 center,
                          inout float2 winding) {
    if (endpoint.x <= reference.x) {
        winding.x -= step * (float(endpoint.y <= center.y) - float(endpoint.y <= reference.y));
    }
    if (endpoint.y <= reference.y && endpoint.x <= center.x) {
        winding.y += step;
    }
}

float4 path_tile_fragment(PathTileFragmentInput input): SV_Target {
    float2 center = floor(input.position.xy) + 0.5;
    PathTile tile = path_tiles[input.tile_id];
    PathPaint paint = path_paints[tile.paint];
    // (Bloxkeep) The soft edges of the scrolling box the path is in.
    float fade = mask_fade(input.position.y, paint.content_mask.fade);
    if (input.background.tag == 0u
        && (any(center < input.curve_box.xy) || any(center > input.curve_box.zw))) {
        return input.background.color0 * float4(1.0, 1.0, 1.0, fade);
    }

    float2 winding = float(tile.backdrop);
    float2 weight = float2(0.0, 0.0);
    [loop]
    for (uint i = 0u; i < tile.curve_count; i++) {
        PathCurve curve = path_curves[tile.curve_start + i];
        if (min(curve.p0.x, curve.p1.x) >= center.x + 0.5) {
            break;
        }
        if (curve.p0.y < center.y + 0.5) {
            add_curve_winding(curve, center, winding, weight);
            correct_for_endpoint(curve.p0, curve.sign, tile.reference, center, winding);
            correct_for_endpoint(curve.p1, -curve.sign, tile.reference, center, winding);
        }
    }

    // Weight the winding computed by each ray by its nearest crossing's distance from the pixel center,
    // using Slug's technique.
    float coverage = max(
        abs(dot(winding, weight)) / max(weight.x + weight.y, 1.0 / 65536.0),
        min(abs(winding.x), abs(winding.y)));
    coverage = paint.even_odd != 0u
        ? 1.0 - abs(1.0 - frac(coverage * 0.5) * 2.0)
        : saturate(coverage);

    if (coverage == 0.0) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 color =
        background_color(input.background, paint.color, paint.bounds, input.position.xy);
    return float4(color.rgb, color.a * coverage * fade);
}

/*
**
**              Underlines
**
*/

struct Underline {
    uint order;
    uint pad;
    Bounds bounds;
    ContentMask content_mask;
    Hsla color;
    float thickness;
    uint wavy;
};

struct UnderlineFragmentInput {
  nointerpolation uint underline_id: TEXCOORD0;
  float4 position: SV_Position;
  nointerpolation float4 color: COLOR;
};

StructuredBuffer<Underline> underlines: register(t1);

UnderlineFragmentInput underline_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint underline_id = batch_start_index + instance_id;
    Underline underline = underlines[underline_id];
    ClippedVertex vertex = clip_to_mask(unit_vertex, underline.bounds, underline.content_mask);
    float4 device_position = to_device_position_impl(vertex.position);
    float4 color = hsla_to_rgba(underline.color);

    UnderlineFragmentInput output;
    output.position = device_position;
    output.color = color;
    bool simple = underline.wavy == 0u && !has_fade(underline.content_mask.fade);
    output.underline_id = underline_id | (simple ? SIMPLE_PRIMITIVE_FLAG : 0u);
    return output;
}

float4 underline_fragment(UnderlineFragmentInput input): SV_Target {
    const float WAVE_FREQUENCY = 2.0;
    const float WAVE_HEIGHT_RATIO = 0.8;

    if ((input.underline_id & SIMPLE_PRIMITIVE_FLAG) != 0u) {
        return input.color;
    }

    Underline underline = underlines[input.underline_id & ~SIMPLE_PRIMITIVE_FLAG];
    float fade = mask_fade(input.position.y, underline.content_mask.fade);
    if (underline.wavy == 0u) {
        return input.color * float4(1., 1., 1., fade);
    }
    float half_thickness = underline.thickness * 0.5;
    float2 origin = underline.bounds.origin;

    float2 st = ((input.position.xy - origin) / underline.bounds.size.y) - float2(0., 0.5);
    float frequency = (M_PI_F * WAVE_FREQUENCY * underline.thickness) / underline.bounds.size.y;
    float amplitude = (underline.thickness * WAVE_HEIGHT_RATIO) / underline.bounds.size.y;

    float sine = sin(st.x * frequency) * amplitude;
    float dSine = cos(st.x * frequency) * amplitude * frequency;
    float distance = (st.y - sine) / sqrt(1. + dSine * dSine);
    float distance_in_pixels = distance * underline.bounds.size.y;
    float distance_from_top_border = distance_in_pixels - half_thickness;
    float distance_from_bottom_border = distance_in_pixels + half_thickness;
    float alpha = saturate(
        0.5 - max(-distance_from_bottom_border, distance_from_top_border));
    return input.color * float4(1., 1., 1., alpha * fade);
}

/*
**
**              Monochrome sprites
**
*/

struct MonochromeSprite {
    uint order;
    uint pad;
    AtlasTile tile;
    Bounds bounds;
    ContentMask content_mask;
    Hsla color;
    TransformationMatrix transformation;
};

struct MonochromeSpriteFragmentInput {
    float4 position: SV_Position;
    float2 tile_position: POSITION;
    nointerpolation float4 color: COLOR;
    nointerpolation float4 fade: TEXCOORD0;
    float4 clip_distance: SV_ClipDistance;
};

StructuredBuffer<MonochromeSprite> mono_sprites: register(t1);

MonochromeSpriteFragmentInput monochrome_sprite_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint sprite_id = batch_start_index + instance_id;
    MonochromeSprite sprite = mono_sprites[sprite_id];
    float4 device_position =
        to_device_position_transformed(unit_vertex, sprite.bounds, sprite.transformation);
    float4 clip_distance = distance_from_clip_rect_transformed(unit_vertex, sprite.bounds, sprite.content_mask, sprite.transformation);
    float2 tile_position = to_tile_position(unit_vertex, sprite.tile);
    float4 color = hsla_to_rgba(sprite.color);

    MonochromeSpriteFragmentInput output;
    output.position = device_position;
    output.tile_position = tile_position;
    output.color = color;
    output.fade = sprite.content_mask.fade;
    output.clip_distance = clip_distance;
    return output;
}

// Adapted from https://github.com/microsoft/terminal/blob/1283c0f5b99a2961673249fa77c6b986efb5086c/src/renderer/atlas/dwrite.hlsl
// Copyright (c) Microsoft Corporation.
// Licensed under the MIT license.

float color_brightness(float3 color) {
    // REC. 601 luminance coefficients for perceived brightness
    return dot(color, float3(0.30f, 0.59f, 0.11f));
}

float light_on_dark_contrast(float enhancedContrast, float3 color) {
    float brightness = color_brightness(color);
    float multiplier = saturate(4.0f * (0.75f - brightness));
    return enhancedContrast * multiplier;
}

float enhance_contrast(float alpha, float k) {
    return alpha * (k + 1.0f) / (alpha * k + 1.0f);
}

float3 enhance_contrast3(float3 alpha, float k) {
    return alpha * (k + 1.0f) / (alpha * k + 1.0f);
}

float apply_alpha_correction(float a, float b, float4 g) {
    float brightness_adjustment = g.x * b + g.y;
    float correction = brightness_adjustment * a + (g.z * b + g.w);
    return a + a * (1.0f - a) * correction;
}

float3 apply_alpha_correction3(float3 a, float3 b, float4 g) {
    float3 brightness_adjustment = g.x * b + g.y;
    float3 correction = brightness_adjustment * a + (g.z * b + g.w);
    return a + a * (1.0f - a) * correction;
}

float apply_contrast_and_gamma_correction(float sample, float3 color, float enhanced_contrast_factor, float4 gamma_ratios) {
    float enhanced_contrast = light_on_dark_contrast(enhanced_contrast_factor, color);
    float brightness = color_brightness(color);

    float contrasted = enhance_contrast(sample, enhanced_contrast);
    return apply_alpha_correction(contrasted, brightness, gamma_ratios);
}

float3 apply_contrast_and_gamma_correction3(float3 sample, float3 color, float enhanced_contrast_factor, float4 gamma_ratios) {
    float enhanced_contrast = light_on_dark_contrast(enhanced_contrast_factor, color);

    float3 contrasted = enhance_contrast3(sample, enhanced_contrast);
    return apply_alpha_correction3(contrasted, color, gamma_ratios);
}

float4 monochrome_sprite_fragment(MonochromeSpriteFragmentInput input): SV_Target {
    float sample = t_sprite.Sample(s_sprite, input.tile_position).r;
    float alpha_corrected = apply_contrast_and_gamma_correction(sample, input.color.rgb, grayscale_enhanced_contrast, gamma_ratios);
    return float4(input.color.rgb, input.color.a * alpha_corrected * mask_fade(input.position.y, input.fade));
}

MonochromeSpriteFragmentInput subpixel_sprite_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    return monochrome_sprite_vertex(vertex_id, instance_id);
}

SubpixelSpriteFragmentOutput subpixel_sprite_fragment(MonochromeSpriteFragmentInput input) {
    float3 sample = t_sprite.Sample(s_sprite, input.tile_position).rgb;
    if (is_bgr) {
        sample = sample.bgr;
    }
    float3 alpha_corrected = apply_contrast_and_gamma_correction3(sample, input.color.rgb, subpixel_enhanced_contrast, gamma_ratios);

    SubpixelSpriteFragmentOutput output;
    output.foreground = float4(input.color.rgb, 1.0f);
    output.alpha = float4(input.color.a * alpha_corrected * mask_fade(input.position.y, input.fade), 1.0f);
    return output;
}

/*
**
**              Polychrome sprites
**
*/

struct PolychromeSprite {
    uint order;
    // Bloxkeep: how far it is turned about its middle, in radians (0: upright, and cut to its mask by its
    // corners; a turned one is cut per pixel, its corner_radii being the mask's).
    float turn;
    AtlasTile tile;
    uint grayscale;
    float opacity;
    Bounds bounds;
    ContentMask content_mask;
    Corners corner_radii;
    // Bloxkeep: the part of the tile drawn, in its pixels from its corner (left, top, width, height).
    float4 cut;
    // Bloxkeep: 1 when drawn as pixel art.
    uint pixelated;
    uint pad;
};

struct PolychromeSpriteFragmentInput {
    nointerpolation uint sprite_id: TEXCOORD0;
    float4 position: SV_Position;
    float2 tile_position: POSITION;
    nointerpolation float opacity: TEXCOORD1;
    // (Bloxkeep) Drawn as pixel art: each texel a hard-edged block when blown up.
    nointerpolation uint pixelated: TEXCOORD2;
    // (Bloxkeep) The middles of the picture's outermost texels: the sampler never mixes in its neighbour in the atlas.
    nointerpolation float4 within: TEXCOORD3;
};

StructuredBuffer<PolychromeSprite> poly_sprites: register(t1);

PolychromeSpriteFragmentInput polychrome_sprite_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint sprite_id = batch_start_index + instance_id;
    PolychromeSprite sprite = poly_sprites[sprite_id];
    ClippedVertex vertex = clip_to_mask(unit_vertex, sprite.bounds, sprite.content_mask);
    if (sprite.turn != 0.0) {
        float2 middle = sprite.bounds.origin + sprite.bounds.size * 0.5;
        float2 from_middle = (unit_vertex - 0.5) * sprite.bounds.size;
        float c = cos(sprite.turn);
        float s = sin(sprite.turn);
        vertex.position = middle + float2(from_middle.x * c - from_middle.y * s, from_middle.x * s + from_middle.y * c);
        vertex.unit_vertex = unit_vertex;
    }
    float4 device_position = to_device_position_impl(vertex.position);
    float2 atlas_size;
    t_sprite.GetDimensions(atlas_size.x, atlas_size.y);
    float2 tile_position = (float2(sprite.tile.bounds.origin) + sprite.cut.xy + vertex.unit_vertex * sprite.cut.zw) / atlas_size;

    PolychromeSpriteFragmentInput output;
    output.position = device_position;
    output.tile_position = tile_position;
    bool simple = sprite.turn == 0.0 && !has_rounded_corners(sprite.corner_radii) && sprite.grayscale == 0u && !has_fade(sprite.content_mask.fade);
    output.sprite_id = sprite_id | (simple ? SIMPLE_PRIMITIVE_FLAG : 0u);
    output.opacity = sprite.opacity;
    output.pixelated = sprite.pixelated;
    float2 first = float2(sprite.tile.bounds.origin);
    output.within = float4(first + 0.5, first + float2(sprite.tile.bounds.size) - 0.5) / atlas_size.xyxy;
    return output;
}

float4 polychrome_sprite_fragment(PolychromeSpriteFragmentInput input): SV_Target {
    float2 uv = clamp(input.tile_position, input.within.xy, input.within.zw);
    if (input.pixelated != 0u) {
        // The middle of the texel this point falls in: the linear sampler then gives that texel alone.
        float2 atlas_size;
        t_sprite.GetDimensions(atlas_size.x, atlas_size.y);
        uv = (floor(uv * atlas_size) + 0.5) / atlas_size;
    }
    float4 color = t_sprite.Sample(s_sprite, uv);
    if ((input.sprite_id & SIMPLE_PRIMITIVE_FLAG) != 0u) {
        return float4(color.rgb, color.a * input.opacity);
    }

    PolychromeSprite sprite = poly_sprites[input.sprite_id];
    if (sprite.grayscale != 0u) {
        color.rgb = dot(color.rgb, GRAYSCALE_FACTORS);
    }
    Bounds within = sprite.bounds;
    if (sprite.turn != 0.0) {
        within = sprite.content_mask.bounds;
    }
    float distance = quad_sdf(input.position.xy, within, sprite.corner_radii);
    color.a *= input.opacity * saturate(0.5 - distance) * mask_fade(input.position.y, sprite.content_mask.fade);
    return color;
}

/*
**
**              Bloxkeep: a picture behind ribbed glass, with a liquid running in a tube over it
**
*/

struct Liquid {
    Bounds bounds;
    ContentMask content_mask;
    Corners corner_radii;
    // The middle of the box on the screen, how many of the box's own units a pixel is, and how much of it shows.
    float2 middle;
    float unit;
    float opacity;
    // The box's own size and the picture's.
    float2 size;
    float2 picture;
    // Where the picture is held (across, down), how far along the liquid is, how near the picture has come.
    float4 anchor;
    float3 light_color; float reach;
    float3 deep_color; float speed;
    float3 shade_color; float time;
    // The tube: its ends across, its height.
    float3 tube; float bad;
    // Waves through the picture: across, down, age, how fast.
    float4 waves[3];
    float4 marks;
    float4 fills;
    float4 pops;
    // The fifth station (mark, fill, pop), and where along the tube something is waited for.
    float4 fifth;
    float station; float good_until; float clear; float on;
    float tube_half; float flow; float row; float pull;
    float bar; float detail; float spin; float liquid_pad;
};

struct LiquidVertexOutput {
    float4 position: SV_Position;
    nointerpolation uint liquid_id: TEXCOORD0;
};

StructuredBuffer<Liquid> liquids: register(t1);

LiquidVertexOutput liquid_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint id = batch_start_index + instance_id;
    ClippedVertex vertex = clip_to_mask(unit_vertex, liquids[id].bounds, liquids[id].content_mask);
    LiquidVertexOutput output;
    output.position = to_device_position_impl(vertex.position);
    output.liquid_id = id;
    return output;
}

float lq_tube(float2 p, float a, float b, float r) {
    p.x -= clamp(p.x, a, b);
    return length(p) - r;
}

float lq_smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.) / k;
    return min(a, b) - h * h * k * .25;
}

float lq_hash(float2 p) {
    return frac(sin(dot(p, float2(41.3, 289.1))) * 43758.5453);
}

float lq_noise(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3. - 2. * f);
    return lerp(lerp(lq_hash(i), lq_hash(i + float2(1., 0.)), f.x), lerp(lq_hash(i + float2(0., 1.)), lq_hash(i + float2(1., 1.)), f.x), f.y);
}

// The picture under a point of the box: it covers the whole box, and comes a little nearer as the launch goes on.
float2 lq_cover(Liquid l, float2 p) {
    float ar = l.size.x / l.size.y, tr = l.picture.x / l.picture.y;
    float2 z = ar > tr ? float2(1., tr / ar) : float2(ar / tr, 1.);
    float2 u = p / l.size - .5;
    u /= 1.03 + .07 * l.anchor.z + .10 * l.anchor.w;
    return clamp(u * z + float2(lerp(z.x * .5, 1. - z.x * .5, l.anchor.x), lerp(z.y * .5, 1. - z.y * .5, l.anchor.y)), .002, .998);
}

float3 lq_soft(Liquid l, float2 u, float lod) {
    float3 c = 0.;
    [unroll] for (int i = 0; i < 8; i++) {
        float a = float(i) * 2.39996, s = sqrt((float(i) + .5) / 8.);
        c += t_sprite.SampleLevel(s_sprite, u + float2(cos(a), sin(a)) * s * exp2(lod) * .8 / l.picture, lod).rgb;
    }
    return c / 8.;
}

float4 liquid_fragment(LiquidVertexOutput input): SV_Target {
    Liquid l = liquids[input.liquid_id];
    float coverage = saturate(.5 - quad_sdf(input.position.xy, l.bounds, l.corner_radii)) * mask_fade(input.position.y, l.content_mask.fade) * l.opacity;
    float2 S = l.size;
    float2 p = (input.position.xy - l.middle) * l.unit + S * .5;
    float TM = l.time, NR = l.station, BH = l.tube_half, D = l.clear, ON = l.on, P = l.reach, FL = l.flow, LEFT = l.row, E = l.bad;
    float a = l.tube.x + BH, b = l.tube.y - BH, head = lerp(a, b, P);
    // Where the glass has cleared: the bead draws the edge along behind it, higher up it leans ahead.
    float up = (l.tube.z - p.y) / S.y;
    float front = head + up * S.x * .17 - l.pull * up * up + (sin(p.y * .021 + TM * 1.15) * 7. + sin(p.y * .047 - TM * 1.8) * 3.5) * FL + D * (S.x * 1.25);
    float d = p.x - front, g = smoothstep(-26., 84., d) * ON;
    float2 q = p;
    float lit = 0.;
    [unroll] for (int i = 0; i < 3; i++) {
        float4 w4 = l.waves[i];
        float2 v = p - w4.xy;
        float r = length(v), big = smoothstep(600., 800., w4.w), w = (r - w4.z * w4.w) / lerp(36., 58., big);
        float k = w4.z <= 0. ? 0. : exp(-w * w) * exp(-w4.z * lerp(1.9, 1.1, big)) * ON * smoothstep(0., .06, w4.z);
        q -= v / max(r, 1.) * k * w * lerp(34., 62., big);
        lit += k * (.45 - w) * lerp(.17, .30, big);
    }
    // Ribbed glass: each rib is a rod that squeezes what is behind it.
    float rib = S.x / floor(S.x / 21.), k = frac(p.x / rib) - .5;
    q.x -= k * rib * 2.7 * g;
    q.x += 20. * exp(-(d + 4.) * (d + 4.) / 260.) * ON * (1. - D);
    float2 u = lq_cover(l, q);
    float3 col = t_sprite.SampleLevel(s_sprite, u, l.detail).rgb;
    [branch] if (g > .002) {
        float3 s = lq_soft(l, u, 1.7);
        float gr = dot(s, float3(.3, .59, .11));
        s = lerp(gr.xxx, s, lerp(1.12, .12, E));
        s = lerp(s, l.shade_color * 2.4 * gr + l.shade_color * .35, .30);
        s *= .50;
        s *= 1. - 1.05 * k * g;
        s += .13 * smoothstep(.36, .47, -k) * lerp(1., s * 3., .55);
        s -= .10 * smoothstep(.40, .5, k);
        col = lerp(col, s, g);
    }
    float glint = .5 + .5 * sin(p.y * .034 + TM * 2.1 + sin(p.y * .011 - TM));
    float ca = exp(-(d + 2.) * (d + 2.) / 14.) * (.30 + .70 * glint * glint);
    col += lerp(1., l.light_color, .25) * ca * .62 * ON * (1. - D);
    col += lit;
    // Words stand on it: there the picture goes soft and dark, so nothing printed in it is read along with them.
    float dk = lerp(smoothstep(S.y * .36, S.y * 1.02, p.y) * .90,
        max((1. - smoothstep(S.x * .34, S.x * .88, p.x)) * .84, max(smoothstep(S.y * .4, S.y, p.y) * .55, smoothstep(S.x * .72, S.x * .94, p.x) * .52 * (1. - D))), LEFT) * ON;
    float tp = (1. - LEFT) * (1. - smoothstep(0., 92., p.y)) * .46 * ON;
    float bl = smoothstep(S.y * .55, S.y * .80, p.y) * (1. - LEFT) * ON;
    [branch] if (bl > .002) {
        col = lerp(col, lq_soft(l, u, 5.2) * 1.05, bl);
    }
    col = lerp(col, l.shade_color * .42, max(dk * lerp(.86, 1., LEFT), tp));
    // The tube, and what runs in it.
    float a2 = lerp(a, head, smoothstep(.02, .80, D) * LEFT), show = l.bar * lerp(1., 1. - smoothstep(.86, .99, D), LEFT);
    [branch] if (show > .001 && abs(p.y - l.tube.z) < NR * 2.6 + BH * 3.) {
        float aa = .75 * l.unit;
        float y = p.y - l.tube.z, t = lq_tube(float2(p.x, y), a2, b, BH), e = E * smoothstep(l.good_until - 2., l.good_until + 10., p.x);
        // The stations: round vessels on the tube. nd: how far the nearest one's glass is, lq: the liquid standing in it.
        float nd = 1e3, lq = 1e3, tgt = 1e5, ds = 1e3, men = 0.;
        float2 nv = 0.;
        float marks[5] = { l.marks.x, l.marks.y, l.marks.z, l.marks.w, l.fifth.x };
        float fills[5] = { l.fills.x, l.fills.y, l.fills.z, l.fills.w, l.fifth.y };
        float pops[5] = { l.pops.x, l.pops.y, l.pops.z, l.pops.w, l.fifth.z };
        [unroll] for (int j = 0; j < 5; j++) {
            float mark = marks[j], fill = fills[j];
            // (Fewer than five: the ones left out stand below 0.)
            [flatten] if (mark >= 0.) {
                float c = lerp(a, b, mark), rr = NR * (1. + pops[j]) * (1. - smoothstep(c + 2., c + 22., a2));
                float2 v = float2(p.x - c, y);
                float ll = length(v) - rr;
                if (ll < nd) { nd = ll; nv = v / max(rr, 1.); }
                ds = min(ds, abs(head - c));
                if (fill < .5 && tgt > 9e4) tgt = c;
                float open = smoothstep(.0, .12, fill) * (1. - smoothstep(.86, 1., fill));
                float su = (rr - 2.) * (1. - 2. * fill) + (sin(v.x * .30 + TM * 6.) * 1.5 + v.x * sin(TM * 7.3) * .10) * open;
                float ln = fill > .01 ? max(ll + 2.2, su - v.y) : 1e3;
                lq = min(lq, ln);
                men = max(men, fill > .01 ? exp(-(v.y - su - 1.) * (v.y - su - 1.) / 1.8) * open * (1. - smoothstep(-3., -2., ll)) : 0.);
            }
        }
        float inn = 1. - smoothstep(-2., 3., nd);
        t = lq_smin(t, nd, NR * .55);
        float inside = 1. - smoothstep(-aa, aa, t), yy = y / lerp(BH, NR, inn);
        float3 tube = lerp(col * .42, 0., .30) + .10 * smoothstep(.2, 1., yy) - .05 * smoothstep(.2, 1., -yy);
        float rim = 1. - smoothstep(.2, 1.3 * max(l.unit, .6), abs(t + .6));
        float want = (1. - smoothstep(NR * 1.2, NR * 1.5, abs(p.x - tgt))) * (1. - smoothstep(-.5, 4., nd));
        tube += rim * lerp(lerp(.10, .34, smoothstep(-.6, 1., yy)), .62 + .20 * sin(TM * 3.4), want) * lerp(1., float3(1., .42, .44), e * want);
        col *= 1. - .30 * exp(-max(t, 0.) * .22) * show * (1. - inside);
        col = lerp(col, tube, inside * show);
        float run = p.x - head;
        float swell = pow(saturate(.5 + .5 * sin(run * .030 - TM * 4.6)), 5.) * exp(run * .0045) * FL;
        float on = smoothstep(.0, .03, P), body = lq_tube(float2(p.x, y), a2, max(head, a2), BH - 2. + swell * 1.6) + (1. - on) * 30.;
        float st = 1. + clamp(l.speed * .00075, -.12, .62);
        float2 bp = float2((p.x - head) / st, y * sqrt(st));
        float loose = smoothstep(NR * .45, NR * 1.35, ds), rb = BH * lerp(.8, 1.72, loose);
        float bead = length(bp) - rb + (1. - on) * 30.;
        float s = lq_smin(lq_smin(body, bead, BH * 1.35), lq, NR * .30);
        col *= 1. - .30 * exp(-max(s - 1., 0.) * .30) * show * (1. - smoothstep(-aa, aa, s)) * (1. - inside);
        float li = 1. - smoothstep(-aa, aa, s);
        [branch] if (li > 0.) {
            float2 fp = float2(run * .018, yy * .75);
            float n = lq_noise(fp + float2(-TM * 1.35, TM * .22) + lq_noise(fp * 1.7 + float2(-TM * .7, 3.)) * 1.5);
            float n2 = lq_noise(float2(run * .055 - TM * 3.1, yy * 1.6 + 5.));
            float3 liq = lerp(l.deep_color, l.light_color, smoothstep(.22, .78, n));
            liq += l.light_color * .28 * smoothstep(.62, .95, n2);
            liq = lerp(liq, lerp(float3(.62, .10, .13), float3(1., .42, .44), n), e);
            liq *= 1.02 - .26 * smoothstep(-.1, 1.1, yy);
            float h1 = (yy + .52) * 4.6, h2 = (yy - .70) * 4.;
            float3 pipe = liq + .60 * exp(-h1 * h1) * (.55 + .45 * n) + .20 * exp(-h2 * h2);
            // Liquid in a station: a ball of it, lit from above, with its own surface while it fills.
            float2 hv = nv - float2(-.34, -.58);
            float3 ball = lerp(liq, l.light_color, .34) * (1.10 - .34 * dot(nv, nv));
            ball += .80 * exp(-dot(hv, hv) * 20.) + .26 * smoothstep(.55, .98, length(nv)) * smoothstep(-.1, .9, nv.y);
            ball += men * .75;
            liq = lerp(pipe, ball, inn);
            // The bead at the front is a lens over the picture.
            float bi = (1. - smoothstep(-rb * .45, 0., bead)) * loose * (1. - inn);
            float2 m = bp / rb;
            float z = sqrt(max(1. - dot(m, m), 0.));
            float3 lens = t_sprite.SampleLevel(s_sprite, lq_cover(l, float2(head, l.tube.z - S.y * .30) + m * rb * lerp(5.5, 1.5, z)), l.detail).rgb;
            float3 bc = lerp(lerp(l.light_color, 1., .42), lens * 1.15, .42 * z);
            bc = lerp(bc, float3(1., .50, .52), e * .8);
            float2 hm = m - float2(-.28, -.46);
            bc += .95 * exp(-dot(hm, hm) * 16.);
            bc += .42 * pow(saturate(1. - z), 2.2) * smoothstep(-.4, 1., m.y);
            bc *= .86 + .2 * z;
            liq = lerp(liq, bc, bi);
            col = lerp(col, liq, li * show);
        }
        // Something is waited for at a station: an arc runs round it, its tail thinning out behind.
        float2 sv = float2(p.x - lerp(a, b, l.fifth.w), y);
        float sr = NR + lerp(6.5, 4.6, LEFT), sl = length(sv);
        [branch] if (l.spin > .002 && sl < sr + 5.) {
            float th = lerp(1.9, 1.45, LEFT), at = TM * 5.4;
            float behind = frac((at - atan2(sv.y, sv.x)) / 6.2831853);
            float tail = saturate(1. - behind / (.58 + .16 * sin(TM * 2.3)));
            float ring = 1. - smoothstep(-aa, aa, abs(sl - sr) - th * lerp(.55, 1., tail));
            float cap = 1. - smoothstep(-aa, aa, length(sv - sr * float2(cos(at), sin(at))) - th);
            float arc = max(ring * tail, cap);
            col *= 1. - .35 * l.spin * show * (1. - smoothstep(th, th + 3.5, abs(sl - sr)));
            col = lerp(col, lerp(l.light_color, 1., .55), max(arc, ring * .20) * l.spin * show);
        }
    }
    return float4(saturate(col + (lq_hash(input.position.xy) - .5) / 255.), coverage);
}

/*
**
**              Bloxkeep: a pill pulled out of its place, thinning behind it as a drop does, on its own shadow
**
*/

struct Drop {
    Bounds bounds;
    ContentMask content_mask;
    // All in the window's own units: the pill's middle and half its size, and what is left of it where it was.
    float2 at;
    float2 half_size;
    float2 rest_at;
    float2 rest_half;
    float4 tint;
    // Its corners, how far the two still reach for each other, a pixel's length, how far it has opened into a card.
    float radius; float neck; float unit; float open;
    // How far it is from its place (its shadow deepens), whether the theme is a light one.
    // `glass`: how much of what is behind it shows through.
    float off; float light; float day; float glass;
    // Hung on the window's top edge: how it flows into it, what is drawn out between the two, and the ones beside it.
    float lip; float strand_x; float2 strand_end;
    float strand_half; float strand_round; float2 joins;
    float4 left_at; float4 left_tint; float4 right_at; float4 right_tint;
    // How much of all of it is there, its shadow too.
    float seen;
    // What is behind it (t_sprite): its corner in the window, how much of the texture it fills, the texture's size.
    float2 behind_at; float2 behind_size; float2 behind_texture; float2 behind_pad;
};

StructuredBuffer<Drop> drops: register(t1);

LiquidVertexOutput drop_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint id = batch_start_index + instance_id;
    ClippedVertex vertex = clip_to_mask(unit_vertex, drops[id].bounds, drops[id].content_mask);
    LiquidVertexOutput output;
    output.position = to_device_position_impl(vertex.position);
    output.liquid_id = id;
    return output;
}

float drop_box(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0.) + length(max(q, 0.)) - r;
}

// How far a pixel is from a drop's trailing end: the bar's round one drawn out by `tail` into half an oval, so that its
// sides leave the bar's without a corner.
float drop_tail(float2 m, float2 from, float2 tail, float big) {
    float2 size = float2(big + abs(tail.x), big), p = m - from;
    p.x *= tail.x < 0. ? -1. : 1.;
    p.y -= tail.y * smoothstep(0., size.x, p.x) * saturate(abs(tail.x) / 12.);
    if (p.x < 0.) {
        return length(p) - big;
    }
    float2 q = p / size;
    float one = length(q);
    return one < .05 ? -big : one * (one - 1.) / length(q / size);
}

// Two shapes as one, the corner where they meet filled with an arc of `r`.
float drop_join(float a, float b, float r) {
    float2 u = max(r - float2(a, b), 0.);
    return max(r, min(a, b)) - length(u);
}

float drop_next(float d, float2 m, float4 at, float r) {
    return at.y < .5 ? d : drop_join(d, drop_box(m - float2(at.x, at.z * .5 - 20.), float2(at.y, at.z * .5 + 20.), at.w), r);
}

bool drop_hangs(Drop l) {
    return l.lip + l.strand_half > 0.;
}

// One hung on the window's top edge, without the edge itself (which casts no shadow).
float drop_hung(Drop l, float2 m) {
    float d = drop_box(m - l.at, l.half_size, l.radius);
    d = drop_next(drop_next(d, m, l.left_at, l.joins.x), m, l.right_at, l.joins.y);
    if (l.strand_half > 0.) {
        // (It leaves the edge and meets the pill straight, whichever way it leans, and is thinnest between them.)
        float t = saturate(m.y / max(l.strand_end.y, 1.)), waist = 1. - .22 * sin(3.14159 * t) * smoothstep(20., 70., l.strand_end.y);
        float2 p = float2(m.x - lerp(l.strand_x, l.strand_end.x, t * t * (3. - 2. * t)), max(m.y - l.strand_end.y + l.strand_half, 0.));
        d = drop_join(d, length(p) - l.strand_half * waist, l.strand_round);
    }
    return d;
}

float drop_far(Drop l, float2 m) {
    if (drop_hangs(l)) {
        return drop_join(drop_hung(l, m), m.y + 3., max(l.lip, l.strand_half > 0. ? l.strand_round : 0.));
    }
    float a = drop_box(m - l.at, l.half_size, l.radius);
    if (l.neck < .01) {
        return a;
    }
    float d = drop_box(m - l.rest_at, l.rest_half, min(l.rest_half.x, l.rest_half.y));
    float h = max(l.neck - abs(a - d), 0.) / l.neck;
    if (l.glass > 1.5) {
        // (Smoked glass trails evenly behind itself; it swells nowhere but there, so its head and foot stay straight.)
        float joined = min(a, d) - h * h * l.neck * .25 * smoothstep(0., 12., abs(m.x - l.at.x) - l.half_size.x + l.radius);
        float2 tail = l.rest_at - l.at;
        return min(joined, drop_tail(m, l.at + float2(sign(tail.x) * (l.half_size.x - l.radius), 0.), tail, l.radius));
    }
    h *= smoothstep(l.at.y - 2., l.at.y + 14., m.y);
    return min(a, d) - h * h * l.neck * .25;
}

// What is behind a pixel of the window, blurred over `r` pixels: taps on a sunflower's turns, each from a smaller size of
// the copy as wide as the room between them.
float3 drop_behind(Drop l, float2 at, float r) {
    float level = clamp(log2(max(r * .55, 1.)), 0., 4.);
    float2 low = .5 * exp2(level) + .5, p = at - l.behind_at;
    float3 sum = 0.;
    const int taps = 20;
    [loop] for (int i = 0; i < taps; i++) {
        float turn = float(i) * 2.399963;
        float2 to = p + r * sqrt((float(i) + .5) / float(taps)) * float2(cos(turn), sin(turn));
        sum += t_sprite.SampleLevel(s_sprite, clamp(to, low, l.behind_size - low) / l.behind_texture, level).rgb;
    }
    return sum / float(taps);
}

// The glass's own colour at a point: a round edge bends most at the rim, each colour a little apart there, and is clear;
// the middle is blurred, so that words stand on it. Toned down (or up, a light one) and tinted, whatever is behind.
float3 drop_glass(Drop l, float2 m, float d, float2 n) {
    float k = 1. / l.unit, band = min(26., l.radius * .96), near = saturate(1. + d / band);
    float lens = 1. - sqrt(max(1. - near * near, 0.)), clear = pow(saturate(near * 1.25 - .25), 1.3);
    float pull = band * 2.3 * lens, r = lerp(lerp(9., 26., l.open), .7, clear) * k;
    float3 c = drop_behind(l, (m - n * pull) * k, r);
    if (near > .05) {
        c.r = drop_behind(l, (m - n * pull * 1.09) * k, r).r;
        c.b = drop_behind(l, (m - n * pull * .91) * k, r).b;
    }
    float grey = dot(c, float3(.3, .59, .11));
    c = max(lerp(grey, c, 1.2), 0.);
    // (No brighter than words on it can bear, but at the rim, where there are none; its hue stays.)
    float most = lerp(.34, .85, clear);
    float3 dark = c * most * (1. - exp(-grey / most)) / max(grey, .01), bright = lerp(c, 1., .45 * (1. - .6 * clear));
    float tint = lerp(.64, .54, l.light) * (1. - .85 * clear);
    return lerp(lerp(dark, bright, l.light), l.tint.rgb * lerp(.8, 1., l.light), tint);
}

// Smoked glass (`glass` 2) in a window that is itself see-through: near black, clearing towards its foot. `a`: how much of
// what is behind it holds back; the colour is only its own light: a hairline along its foot that dies away towards the
// ends, a fainter one on its head, and a grain too fine to see that keeps the long dark slope from breaking into steps.
float3 drop_smoke(Drop l, float2 m, float yy, float2 n, float d, out float a) {
    float y = saturate(yy), x = (m.x - l.at.x) / l.half_size.x;
    a = 1. - lerp(.05, .62, y * y * y);
    float line_ = 1. - smoothstep(.1, 1., abs(d + .55)), ends = 1. - .8 * smoothstep(.25, 1., abs(x));
    float foot = pow(saturate(n.y), 2.), head = pow(saturate(-n.y), 2.);
    float3 c = .034 + line_ * (.05 + ends * (foot * .34 + head * .1));
    return c + (frac(sin(dot(floor(m / l.unit), float2(12.9898, 78.233))) * 43758.5453) - .5) * .009;
}

// A clear lens (`glass` 3) lying on what is drawn: a little larger in its middle, bent only close to its rim, where the
// colours part (more at its round ends than along its sides, where words come near), and never blurred.
float3 drop_lens(Drop l, float2 m, float d, float2 n) {
    float k = 1. / l.unit, band = min(9., l.radius * .45), near = saturate(1. + d / band);
    float pull = band * lerp(.75, 1.25, n.x * n.x) * (1. - sqrt(max(1. - near * near, 0.)));
    float2 from = l.at + (m - l.at) / lerp(1.12, 1.03, saturate((l.half_size.x - 24.) / 40.));
    float3 c;
    [unroll] for (int i = 0; i < 3; i++) {
        float2 at = clamp((from - n * pull * (1.14 - .14 * float(i))) * k - l.behind_at, .5, l.behind_size - .5);
        c[i] = t_sprite.SampleLevel(s_sprite, at / l.behind_texture, 0.)[i];
    }
    return c * 1.05 + .045 + .05 * near * near;
}

float4 drop_fragment(LiquidVertexOutput input): SV_Target {
    Drop l = drops[input.liquid_id];
    float2 m = input.position.xy * l.unit;
    float fade = mask_fade(input.position.y, l.content_mask.fade) * l.seen;
    bool hangs = drop_hangs(l);
    // (Hung beside others: each draws its own part of the shape they make, and their colours run into each other there.)
    if (l.left_at.y > .5) {
        float seam = (l.left_at.x + l.left_at.y + l.at.x - l.half_size.x) * .5, w = .5 - .5 * smoothstep(0., 26., m.x - seam);
        if (m.x < seam) discard;
        l.tint.rgb = lerp(l.tint.rgb, l.left_tint.rgb, w);
        l.light = lerp(l.light, l.left_tint.a, w);
    }
    if (l.right_at.y > .5) {
        float seam = (l.right_at.x - l.right_at.y + l.at.x + l.half_size.x) * .5, w = .5 - .5 * smoothstep(0., 26., seam - m.x);
        if (m.x >= seam) discard;
        l.tint.rgb = lerp(l.tint.rgb, l.right_tint.rgb, w);
        l.light = lerp(l.light, l.right_tint.a, w);
    }
    float d = drop_far(l, m), off = l.off;
    float2 cast = m - float2(0., lerp(5., 16., off));
    float spread = lerp(7., 30., off), below = max((hangs ? drop_hung(l, cast) : drop_far(l, cast)) + lerp(5., 9., off), 0.);
    float near = max(hangs ? drop_hung(l, m) : d, 0.);
    float shade = (lerp(.38, .52, off) * exp(-below * below / (spread * spread)) + .22 * exp(-near * near / 6.)) * lerp(1., .5, l.light) * lerp(1., .55, l.day) * off;
    bool smoke = l.glass > 1.5 && l.glass < 2.5;
    if (smoke) {
        // (A window of its own ends close by: the shadow is gone before that.)
        below = max(drop_far(l, m - float2(0., 2.5)) + 1.5, 0.);
        shade = .38 * exp(-below * below / 34.);
    }
    float cover = 1. - smoothstep(-.5 * l.unit, .75 * l.unit, d);
    if (cover <= 0.) {
        return float4(0., 0., 0., shade * fade);
    }
    float2 e = float2(.6, 0.);
    float2 n = normalize(float2(drop_far(l, m + e.xy) - drop_far(l, m - e.xy), drop_far(l, m + e.yx) - drop_far(l, m - e.yx)) + 1e-6);
    float yy = (m.y - l.at.y) / l.half_size.y * .5 + .5;
    float3 ground = l.tint.rgb;
    if (smoke) {
        float held;
        float3 light = saturate(drop_smoke(l, m, yy, n, d, held));
        float sum = cover * held + shade * (1. - cover);
        return float4(saturate(light * cover / max(sum, 1e-4)), sum * fade);
    }
    if (l.glass > 2.5) {
        ground = drop_lens(l, m, d, n);
    } else if (l.glass > 0.) {
        ground = lerp(ground, drop_glass(l, m, d, n), l.glass);
    }
    float3 c = ground + lerp(.045, .012, saturate(l.open)) * (1. - smoothstep(0., .62, yy)) * (1. - l.light);
    // Its edge, lit from above and a little from the left; the light slides along it as it is carried across the window.
    float a = dot(n, normalize(float2(-.28 - l.glass * .9 * (l.at.x / (global_viewport_size.x * l.unit) - .5), -1.))), rim = 1. - smoothstep(.35, 1.45, abs(d + .75));
    if (l.glass > 2.5) {
        // (A lens is lit at two corners across from each other; between them its rim is hardly there.)
        float across = abs(dot(n, float2(-.5, -.866)));
        c += rim * (.05 + .42 * pow(across, 4.)) + .05 * exp(d / 3.);
        return float4(saturate(c) * cover * l.tint.a / max(cover * l.tint.a + shade * (1. - cover), 1e-4), (cover * l.tint.a + shade * (1. - cover)) * fade);
    }
    c += rim * (.07 + .36 * pow(max(a, 0.), 1.6) + .17 * pow(max(-a, 0.), 2.2)) * (1. - l.light);
    c = lerp(c, ground * .86, rim * l.light * .6);
    c += .05 * exp(d / 4.) * (.35 + max(a, 0.)) * (1. - l.light);
    float body = cover * l.tint.a, all = body + shade * (1. - cover);
    return float4(saturate(c) * body / max(all, 1e-4), all * fade);
}

/*
**
**              Bloxkeep: a scene that lives: water, a curtain of light in the sky, a galaxy
**
*/

// The wind over a painting: where the whole of it lies on the screen, where its map lies in its texture, its own size
// in its pixels, the time, how strong. (All zero: none.)
struct Wind {
    float4 at;
    float4 map;
    float2 size;
    float time;
    float strength;
};

struct Living {
    Bounds bounds;
    ContentMask content_mask;
    Corners corner_radii;
    // The whole scene's top left corner on the screen, and a pixel's length in its height.
    float2 origin; float unit; float opacity;
    // 0: water and light over a picture, 1: a galaxy; how blurred it is seen (through glass); its time; its width in its height.
    float kind; float soft; float time; float wide;
    // Down the picture: where the water begins, and where its plane would meet the eye's own height.
    float shore; float level;
    // The waves: how many, how fast they are carried across, how high.
    float scale; float drift; float height;
    // How much the water mirrors, how much of its painted body shows, how blurred that body is.
    float mirror; float painted; float blur;
    // How alive the curtain is, how bright the mirrored sky, how far up it reaches; the water seen from right above.
    float curtain; float bright; float reach; float above;
    float3 deep; float flow;
    float3 glow; float living_pad;
    // The sun or the moon: across (of the width), down, how wide, how strong.
    float4 light;
    Wind wind;
};

StructuredBuffer<Living> livings: register(t1);

struct LivingVertexOutput {
    float4 position: SV_Position;
    nointerpolation uint living_id: TEXCOORD0;
};

LivingVertexOutput living_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint id = batch_start_index + instance_id;
    ClippedVertex vertex = clip_to_mask(unit_vertex, livings[id].bounds, livings[id].content_mask);
    LivingVertexOutput output;
    output.position = to_device_position_impl(vertex.position);
    output.living_id = id;
    return output;
}

// The scene's picture: its colours, and in its alpha where it is water (or open sky, over the shore).
#define SCENE(u, l) t_sprite.SampleLevel(s_sprite, u, l)

float2 sc_hash2(float2 p) {
    float3 q = frac(float3(p.xyx) * float3(.1031, .1030, .0973));
    q += dot(q, q.yzx + 33.33);
    return frac((q.xx + q.yz) * q.zy);
}

float sc_noise(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3. - 2. * f);
    float a = sc_hash2(i).x, b = sc_hash2(i + float2(1., 0.)).x, c = sc_hash2(i + float2(0., 1.)).x, d = sc_hash2(i + float2(1., 1.)).x;
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

// (Slots 2 and 3 are the paths' for the whole frame.)
Texture2D<float4> t_to: register(t4);

// How far a painting gives here (0 to 1 each way over it): boughs, leaves, what bows from its root.
float3 wind_gives(float2 u, Wind w) {
    float2 whole;
    t_to.GetDimensions(whole.x, whole.y);
    if (whole.x < 1.) return float3(0., 0., 0.);
    float2 at = clamp(w.map.xy + saturate(u) * w.map.zw, w.map.xy + .5, w.map.xy + w.map.zw - .5);
    return t_to.SampleLevel(s_sprite, at / whole, 0.).rgb;
}

// Where the wind has taken what is painted at p (the painting's own pixels) by now, in those pixels. m: how it gives.
// Gusts cross the painting from the left as long fronts, with calm between; everything in one place answers the same gust,
// each in its own way: a bough leans and swings back slowly, its leaves tremble in patches out of step with each other,
// grass bows as the front passes over it and shivers after.
float2 wind_way(float2 p, float3 m, float t) {
    float calm = .45 + .55 * smoothstep(.25, .7, sc_noise(float2(t * .055, 3.7)));
    float front = p.x + p.y * .4;
    float gust = smoothstep(.25, .7, sc_noise(float2(front / 620. - t * .42, p.y / 1300. + t * .04))) * calm;
    float gusts = gust * (.75 + .5 * sc_noise(float2(front / 190. - t * 1.15, p.y / 420.)));
    float2 way = 0.;
    // Boughs: a slow swing about where the gust holds them.
    float a = p.x / 260. + p.y / 330.;
    float swing = sin(t * 1.35 - a) + .45 * sin(t * 2.3 - a * 2.1 + 1.);
    way += m.r * float2(10.5 * gusts + 5.7 * swing * (.4 + .6 * gust), 4.2 * gusts + 2.8 * sin(t * 1.35 - a - 1.1) * (.4 + .6 * gust));
    // Leaves: small patches, each going its own little round.
    float2 q = p + 26. * float2(sc_noise(p / 58.), sc_noise(p / 58. + 17.));
    float2 leaf = float2(sin(q.x / 12.5 + q.y / 19. - t * 5.3) + .6 * sin(q.x / 21. - q.y / 11. + t * 7.9),
                         sin(q.x / 17. - q.y / 13. - t * 6.1 + 1.9) + .6 * sin(q.x / 10.5 + q.y / 23. + t * 4.7));
    way += m.g * leaf * float2(1.7, 1.4) * (.22 + 1.25 * gusts);
    // Grass, reeds, flowers: bowed from the root, the tip lowest when it is furthest.
    float bow = 19. * gusts + (4.2 * sin(t * 2.1 - p.x / 105.) + 2.1 * sin(t * 4.4 - p.x / 41. + p.y / 60.)) * (.35 + .65 * gust);
    way += m.b * float2(bow, abs(bow) * .16);
    return way;
}

// The scene's picture at u (0 to 1 each way), its sky's curtain of light alive when curtain is over 0.
float3 sc_sky(float2 u, float lod, float t, float curtain) {
    float4 c = SCENE(u, lod);
    if (curtain <= 0.) return c.rgb;
    // How much of the curtain is here: green over the night's blue, from a blurred look so stars don't count.
    float3 g = SCENE(u, max(lod, 3.5)).rgb;
    float lit = smoothstep(.03, .16, g.g - max(g.r, g.b * .72));
    // The curtain swings as a hanging cloth: slow folds running along it, its foot rising and falling with them.
    float a = sin(u.x * 9. - t * .33) + .6 * sin(u.x * 21. + t * .47 + 1.3);
    float b = sin(u.x * 13. + t * .41) + .5 * sin(u.x * 29. - t * .63 + .7);
    // (Still along the ridges: what is moved is the open sky alone.)
    float open = smoothstep(.45, 1., (SCENE(u, 4.).a + SCENE(u, 5.).a + SCENE(u, 6.).a) / 3.) * saturate(u.y * 30.);
    float2 to = u + float2(a * .0075, b * .0085) * curtain * open;
    float4 m = SCENE(to, lod);
    // (Never a mountain's pixel in the sky.)
    c.rgb = lerp(c.rgb, m.rgb, c.a * m.a);
    // Rays: narrow lights running along it both ways, flaring where they meet.
    float x = to.x * 1.6;
    float r1 = sc_noise(float2(x * 34. - t * .55, t * .21));
    float r2 = sc_noise(float2(x * 71. + t * .8, t * .33 + 9.));
    float wide = sc_noise(float2(x * 5.5 + t * .16, t * .12 + 4.));
    float ray = .72 + 1.25 * r1 * r1 * (.5 + r2);
    float flare = .74 + .8 * smoothstep(.3, .85, wide);
    float gain = lerp(1., ray * flare, lit * curtain * c.a);
    return c.rgb * gain;
}

// One wave: its height and slope along its own way (a sharp crest, a long trough).
float2 sc_wave(float x) {
    float w = exp(sin(x) - 1.);
    return float2(w, -w * cos(x));
}

// Water seen from its shore. p: this point in the picture (both by its height, x from its middle), px: one screen
// pixel in the same measure.
float4 sc_water(float2 p, float px, Living w) {
    float2 u = float2(p.x / w.wide + .5, p.y);
    // (What stands before the water moves in the wind: the water shows round it where it is now.)
    float2 stands = u;
    if (w.wind.strength > 0.) {
        float3 m = wind_gives(u, w.wind);
        if (max(m.r, max(m.g, m.b)) > .004) stands -= wind_way(u * w.wind.size, m, w.wind.time) * w.wind.strength / w.wind.size;
    }
    float mask = SCENE(stands, 0.).a;
    if ((p.y < w.shore - px * 2. && w.above < .5) || mask <= .004) return float4(0., 0., 0., 0.);
    float t = w.time;
    // Where this point is on the water: far away, in the heights of the eye over it.
    float v = max(p.y - w.level, .004);
    float far = .5 / v;
    // (From right above it is as far everywhere, and mirrors only the light of the sky.)
    if (w.above > .5) far = .8;
    float2 at = (w.above > .5 ? p * 1.4 : float2(p.x * far, far)) * w.scale;
    at += float2(w.drift, w.flow) * t;
    // One pixel's size on the water, across and away from us.
    float2 foot = (w.above > .5 ? float2(px, px) * 1.4 : float2(px * far, px * far * far * 2.)) * w.scale;
    float2 slope = 0.;
    float height = 0., sum = 0., lost = 0.;
    float freq = 1., amp = 1., turn = .6, speed = 1.35;
    [unroll] for (int i = 0; i < 11; i++) {
        float2 dir = float2(sin(turn), cos(turn));
        float2 q = foot * dir * freq;
        float keep = exp(-dot(q, q) * .55);
        float2 k = sc_wave(dot(dir, at) * freq + t * speed + float(i) * 1.7);
        slope += dir * k.y * amp * keep * freq;
        lost += amp * amp * freq * freq * (1. - keep) * .08;
        height += (k.x - .5) * amp * keep;
        // (Each wave pushes the next, smaller ones along: crests gather, the pattern never lines up.)
        at += dir * k.y * amp * .22;
        sum += amp;
        turn += 2.399;
        freq *= 1.23; amp *= .81; speed *= 1.075;
    }
    // Calmer and rougher stretches, long across the water.
    float gust = sc_noise(float2(at.x * .10 + t * .05, at.y * .16 - t * .09));
    float rough = w.height * lerp(.45, 1.35, smoothstep(.2, .8, gust));
    slope *= rough / sum; height /= sum;
    float blur = sqrt(lost) / sum * rough;

    // What it mirrors: the picture over the shore, upside down, moved by the slope of the wave.
    float2 r = float2(u.x + slope.x * .08 / w.wide, w.shore - (p.y - w.shore) * w.reach - slope.y * .24);
    r.y = min(r.y, w.shore - .002 - abs(slope.y) * .02);
    r.y = max(r.y, .004);
    float lod = max(.6 + blur * 10. + v * 1.2, w.soft * 4.);
    float3 sky = sc_sky(r, lod, t, w.curtain) * .55
        + sc_sky(clamp(r + float2(0., -.012 - blur * .22), .004, w.shore - .002), lod + .8, t, w.curtain) * .25
        + sc_sky(clamp(r + float2(0., .012 + blur * .22), .004, w.shore - .002), lod + .8, t, w.curtain) * .20;

    // The water's own body: what was painted there (the reflections of what stands near), softened, seen through the
    // wave; deeper toward us.
    float2 b = u + slope * float2(.055 / w.wide, .05);
    b.y = max(b.y, w.shore + .004);
    float3 body = SCENE(b, w.blur).rgb;
    if (w.above > .5) {
        // Light gathered by the waves on the bed: bright threads that part and meet.
        float n1 = sc_noise(at * 1.7 + slope * 1.6 + float2(t * .17, t * .11)), n2 = sc_noise(at * 1.7 - slope * 1.6 - float2(t * .13, t * .19) + 5.);
        float web = pow(1. - abs(n1 - n2), 9.);
        float3 c = SCENE(u + slope * float2(.02 / w.wide, .02), max(w.blur * .3, w.soft * 4.)).rgb;
        c *= 1. + (slope.x + slope.y) * .55;
        c += w.glow * (web * .13 + smoothstep(.62, .95, height * 1.6 + .4 + (slope.x - slope.y) * .4) * .14);
        return float4(c, mask);
    }
    float cosine = saturate(v * 1.25 + slope.y * .9 + .05);
    float see = pow(1. - cosine, 2.1);
    float3 deep = lerp(body * .42, w.deep, .45);
    float3 under = lerp(deep, body, w.painted);
    // (Water at night gives back a little more than the eye sees of the sky: its lights are what it is seen by.)
    float3 c = lerp(under, sky * w.bright, saturate(see * w.mirror));
    // A wave's face toward us is lit through; its back is dark.
    c *= 1. + clamp(slope.y * 1.6, -.35, .5) * saturate(v * 6.);
    // The light's path: every face that throws the sun or the moon at us.
    float2 l = float2((r.x - w.light.x) * w.wide, r.y - w.light.y);
    float path = exp(-dot(l, l) / (w.light.z * w.light.z)) + .35 * exp(-dot(l, l) / (w.light.z * w.light.z * 9.));
    float spark = smoothstep(.25, .9, height * 2.2 + slope.y * 3.);
    c += w.glow * path * w.light.w * (.35 + 1.6 * spark);
    // Crests catching the sky's brightest.
    c += sc_sky(float2(u.x, w.shore * .45), 6., t, 0.) * smoothstep(.52, .95, height * 1.7 + .35) * .35 * see * w.mirror;
    // The far shore's dark line on the water, and the haze over what is far.
    float edge = saturate((p.y - w.shore) / .012);
    c = lerp(c * .72, c, edge);
    return float4(c, mask);
}

// The same curtain laid over the scene's own full-size picture: clear where nothing of it moves, so the stars stay sharp.
float4 sc_curtain(float2 u, float lod, float t, float curtain) {
    float4 c = SCENE(u, lod);
    float3 g = SCENE(u, max(lod, 3.5)).rgb, h = SCENE(u, max(lod, 5.)).rgb;
    float lit = smoothstep(.015, .05, max(g.g - max(g.r, g.b * .72), h.g - max(h.r, h.b * .72)));
    return float4(sc_sky(u, lod, t, curtain), c.a * lit);
}

// A galaxy seen from space, its disc drawn once and turned here. Stars and gas are worked out per pixel.
// (The noise is in the picture's alpha, in tiles half its width that go on into each other, 32 cells to a tile:
// living.rs, clouds.)
float gx_fbm(float2 p, float lod) {
    return SCENE(frac(p / 32.) * .5 + .25, lod).a;
}
// Stars on a grid: one at most in each cell, `size` in cells, twinkling.
float3 gx_stars(float2 p, float size, float some, float t, float px) {
    float2 i = floor(p), f = frac(p) - .5;
    float2 h = sc_hash2(i);
    if (h.x > some) return float3(0., 0., 0.);
    float2 g = sc_hash2(i + 41.3);
    float2 d = f - (g - .5) * .7;
    float r = max(size * (.35 + g.x), px * .75);
    float dim = size * (.35 + g.x) / r;
    float b = exp(-dot(d, d) / (r * r) * 2.) * dim * dim;
    b *= .72 + .28 * sin(t * (1.2 + 3. * h.y) + h.y * 40.);
    float3 tint = lerp(float3(.62, .78, 1.), float3(1., .84, .68), smoothstep(.55, .95, g.y));
    return tint * b * (.4 + 1.6 * h.y * h.y);
}
// p: the picture, its middle 0 0, its height 1; px one pixel's length.
float3 gx_galaxy(float2 p, float px, float t, float soft) {
    // (Its heart right of the middle and low: a page's titles are at the left, over the dark.)
    p -= float2(.17, .075);
    // The eye: over the disc, near enough for it to run out of the picture, drifting a little.
    float roll = -.34 + .012 * sin(t * .05);
    float2 q = float2(p.x * cos(roll) - p.y * sin(roll), p.x * sin(roll) + p.y * cos(roll));
    float lean = .56 + .02 * sin(t * .037);
    float3 eye = float3(-.16, 1.02 * sin(lean), -1.02 * cos(lean)) * 1.12;
    float3 fw = normalize(float3(-.05, 0., .05) - eye);
    float3 rt = normalize(float3(fw.z, 0., -fw.x)), up = float3(fw.y * rt.z, fw.z * rt.x - fw.x * rt.z, -fw.y * rt.x);
    up = -up * sign(-up.y);
    float3 ray = normalize(fw * 1.05 + rt * q.x - up * q.y);
    // Far stars and faint far gas.
    float2 s = q * 1.0 + float2(t * .0006, 0.);
    float3 c = float3(.0015, .002, .009);
    float cloud = gx_fbm(s * 2.3 + 4., 0.);
    c += float3(.045, .016, .10) * smoothstep(.45, .9, cloud) + float3(.006, .028, .085) * smoothstep(.5, .95, gx_fbm(s * 1.7 + 19., 0.));
    c += gx_stars(s * 34., .045, .30, t, px * 34.) * .8 + gx_stars(s * 80. + 9., .06, .26, t, px * 80.) * .4;
    // Through frosted glass: only its broad light, for next to nothing.
    [branch] if (soft > .5) {
        float2 a = eye.xz + ray.xz * (-eye.y / ray.y);
        float ang = t * .021, r = length(a);
        float2 d = float2(a.x * cos(ang) + a.y * sin(ang), -a.x * sin(ang) + a.y * cos(ang));
        float3 m = SCENE(d / 2.08 + .5, 5.3).rgb;
        float near = acos(min(max(dot(ray, normalize(-eye)), 0.), 1.));
        c = float3(.004, .004, .012) + float3(.012, .006, .02) * cloud;
        c += m * m * lerp(.3, 1., smoothstep(.04, .5, r)) * smoothstep(1.2, .75, r) * step(ray.y, 0.);
        c += float3(1., .72, .42) * (exp(-near * near * 120.) * .3 + exp(-near * 11.) * .17) + float3(.42, .16, .55) * exp(-near * 5.) * .10;
        c = 1. - exp(-c * 1.5);
        return sqrt(c * c * .25 + c * .75);
    }
    // The disc in slabs, from its far side up to the near one, each hiding a little of what is behind.
    float turn = t * .021;
    float cs = cos(turn), sn = sin(turn);
    [unroll] for (int k = 0; k < 6; k++) {
        float h = (float(k) - 2.5) * .017;
        float far = (h - eye.y) / ray.y;
        if (far <= 0.) continue;
        float2 a = eye.xz + ray.xz * far;
        float r = length(a);
        if (r > 1.25) continue;
        float2 d = float2(a.x * cs + a.y * sn, -a.x * sn + a.y * cs);
        // Gas drawn out along the arms: noise on the arm's own curve, thinning with the height.
        float th = atan2(d.y, d.x), lg = log(max(r, .02));
        float2 arm = float2(cos(th - lg * 2.75), sin(th - lg * 2.75));
        float lod = log2(max(px * far * 512. / max(abs(ray.y), .2), 1.));
        float g1 = gx_fbm(arm * 2.6 + lg * 3.4 + float(k) * .31, 0.);
        float g2 = gx_fbm(d * 13. + arm * 1.5 + float(k) * .57, max(lod - 1.2, 0.));
        float gas = smoothstep(.22, .82, g1 * .5 + g2 * .5);
        float2 bend = (float2(g1, g2) - .5) * .075 * smoothstep(.06, .4, r);
        float3 m = SCENE(d / 2.08 + .5 + bend * .5, max(lod, .4)).rgb;
        m *= m;
        float thin = exp(-h * h * 900. / (.18 + 1.6 * exp(-r * r * 30.)));
        float hole = smoothstep(.5, .78, gx_fbm(arm * 3.4 + lg * 5. + 11., 0.)) * smoothstep(.1, .3, r);
        float edge = smoothstep(1.2, .75, r);
        float3 lit = m * (.10 + 2.7 * gas * gas) * (1. - .55 * hole) * thin * edge * .85 * lerp(.34, 1., smoothstep(.04, .5, r));
        float cover = saturate((dot(m, float3(.4, .4, .4)) * gas * .5 + hole * .62) * thin * edge);
        c = c * (1. - cover) * lerp(float3(1., 1., 1.), float3(1., .82, .74), hole * .8 * thin * edge) + lit;
        // The arms' own stars, thick where the arms are.
        float many = saturate(dot(m, float3(.8, .8, .8)) * 1.6);
        c += gx_stars(d * (62. + float(k) * 13.), .085, many * .8, t, px * far * 62.) * thin * (.7 + many) * edge;
    }
    // The heart's light over everything.
    float toward = max(dot(ray, normalize(-eye)), 0.);
    float near = acos(min(toward, 1.));
    c += float3(1., .72, .42) * (exp(-near * near * 900.) * 1.1 + exp(-near * 11.) * .20) + float3(.42, .16, .55) * exp(-near * 5.) * .10;
    // Bright lights roll off to white rather than clip.
    // A few near stars, crossed by their own light.
    float2 n = q * 5. + float2(t * .004, 3.);
    float2 cell = floor(n);
    float2 pick = sc_hash2(cell + 77.);
    if (pick.x > .80) {
        float2 o = frac(n) - .5 - (sc_hash2(cell + 13.) - .5) * .5;
        float beat = .75 + .25 * sin(t * (.6 + pick.y) + pick.y * 30.);
        float far = dot(o, o);
        float glow = exp(-far * 5000.) * 2. + .0011 / (far * 22. + .006) * exp(-far * 60.);
        float cross = exp(-abs(o.x) * 260.) * exp(-abs(o.y) * 20.) + exp(-abs(o.y) * 260.) * exp(-abs(o.x) * 20.);
        c += lerp(float3(.55, .75, 1.), float3(1., .8, .6), step(.7, pick.y)) * (glow + cross * .5) * beat;
    }
    c = 1. - exp(-c * 1.5);
    c = c * c * .25 + c * .75;
    // (The heart glows, but words can still be read over it.)
    float light = dot(c, float3(.3, .55, .15));
    c = lerp(light.xxx, c, 1.22) / (1. + .34 * light);
    return sqrt(c);
}

float4 living_fragment(LivingVertexOutput input): SV_Target {
    Living w = livings[input.living_id];
    float2 u = (input.position.xy - w.origin) * w.unit;
    float cover = w.opacity * saturate(.5 - quad_sdf(input.position.xy, w.bounds, w.corner_radii)) * mask_fade(input.position.y, w.content_mask.fade);
    if (w.kind > .5) {
        return float4(gx_galaxy(float2(u.x - w.wide * .5, u.y - .5), w.unit, w.time, w.soft), cover);
    }
    float4 c;
    if (w.curtain > 0. && u.y < w.shore) {
        c = sc_curtain(float2(u.x / w.wide, u.y), w.soft * 4., w.time, w.curtain);
    } else {
        c = sc_water(float2(u.x - w.wide * .5, u.y), w.unit, w);
    }
    return float4(saturate(c.rgb), c.a * cover);
}

/*
**
**              Bloxkeep: a picture on its way into the next one
**
*/

struct Mix {
    Bounds bounds;
    ContentMask content_mask;
    // Where each lies on the screen, and in its texture (left, top, width, height).
    float4 from_at;
    float4 to_at;
    float4 from_cut;
    float4 to_cut;
    float along;
    float opacity;
    // How much of the second is mixed in; the sides another picture goes on at (1 left, 2 right, 4 top, 8 foot).
    float share;
    uint flush;
    // Its net of ways: how long one is, the box it lies over, how many corners it has either way (none: 0).
    float2 net_unit;
    float4 net_at;
    float2 net_size;
    // The point all of it is turned about, and the turn's sine and cosine.
    float2 pivot;
    float2 turn;
    // The first alone, in this wind (its map is the second then).
    Wind wind;
};

StructuredBuffer<Mix> mixes: register(t1);
StructuredBuffer<float2> mix_ways: register(t5);

// The way of what is at this pixel, from the first picture to the second.
float2 mix_way(float2 at, Mix m) {
    if (m.net_size.x < 2.) return float2(0., 0.);
    float2 u = saturate((at - m.net_at.xy) / max(m.net_at.zw, float2(.001, .001)));
    if (m.net_unit.x < 0.) u.x = 1. - u.x;
    float2 g = u * (m.net_size - 1.);
    float2 c = min(floor(g), m.net_size - 2.);
    float2 f = g - c;
    uint k = uint(c.y) * uint(m.net_size.x) + uint(c.x), row = uint(m.net_size.x);
    float2 top = lerp(mix_ways[k], mix_ways[k + 1], f.x), foot = lerp(mix_ways[k + row], mix_ways[k + row + 1], f.x);
    return lerp(top, foot, f.y) * m.net_unit;
}

LivingVertexOutput mix_vertex(uint vertex_id: SV_VertexID, uint instance_id: SV_InstanceID) {
    float2 unit_vertex = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    uint id = batch_start_index + instance_id;
    ClippedVertex vertex = clip_to_mask(unit_vertex, mixes[id].bounds, mixes[id].content_mask);
    LivingVertexOutput output;
    output.position = to_device_position_impl(vertex.position);
    output.living_id = id;
    return output;
}

// One of the two at this pixel, which shows what is at `at` of it, its colour times its alpha; nothing outside its box.
float4 mix_part(Texture2D<float4> t, float2 pixel, float2 at, float4 box, float4 cut, uint flush) {
    float2 u = (at - box.xy) / max(box.zw, float2(.001, .001));
    // (On a side it goes on at, the pixel must be in the box, not what it shows.)
    float2 v = (pixel - box.xy) / max(box.zw, float2(.001, .001));
    float4 past = float4((flush & 1u) ? v.x : u.x, (flush & 4u) ? v.y : u.y, 1. - ((flush & 2u) ? v.x : u.x), 1. - ((flush & 8u) ? v.y : u.y));
    if (cut.z <= 0. || any(past < 0.)) return float4(0., 0., 0., 0.);
    float2 whole;
    t.GetDimensions(whole.x, whole.y);
    float2 dot_at = clamp(cut.xy + u * cut.zw, cut.xy + .5, cut.xy + cut.zw - .5);
    float4 c = t.SampleLevel(s_sprite, dot_at / whole, 0.);
    return float4(c.rgb * c.a, c.a);
}

// The first at this pixel, read between its pixels without going soft (Catmull and Rom's curve, in nine readings): what
// moves by parts of a pixel would blur each time it is between two.
float4 mix_sharp(float2 at, float4 box, float4 cut) {
    float2 u = (at - box.xy) / max(box.zw, float2(.001, .001));
    if (u.x < 0. || u.y < 0. || u.x > 1. || u.y > 1.) return float4(0., 0., 0., 0.);
    float2 whole;
    t_sprite.GetDimensions(whole.x, whole.y);
    float2 d = cut.xy + u * cut.zw, c = floor(d - .5) + .5, f = d - c;
    float2 w0 = f * (-.5 + f * (1. - .5 * f)), w1 = 1. + f * f * (-2.5 + 1.5 * f), w2 = f * (.5 + f * (2. - 1.5 * f)), w3 = f * f * (-.5 + .5 * f);
    float2 w12 = w1 + w2, least = cut.xy + .5, most = cut.xy + cut.zw - .5;
    float2 x[3] = { clamp(c - 1., least, most) / whole, clamp(c + w2 / w12, least, most) / whole, clamp(c + 2., least, most) / whole };
    float2 k[3] = { w0, w12, w3 };
    float4 sum = 0.;
    [unroll] for (int i = 0; i < 3; i++) {
        [unroll] for (int j = 0; j < 3; j++) {
            float4 s = t_sprite.SampleLevel(s_sprite, float2(x[i].x, x[j].y), 0.);
            sum += float4(s.rgb * s.a, s.a) * k[i].x * k[j].y;
        }
    }
    sum.a = saturate(sum.a);
    return float4(clamp(sum.rgb, 0., sum.a), sum.a);
}

float4 mix_fragment(LivingVertexOutput input): SV_Target {
    Mix m = mixes[input.living_id];
    if (m.wind.strength > 0.) {
        float2 u = (input.position.xy - m.wind.at.xy) / m.wind.at.zw;
        float3 g = wind_gives(u, m.wind);
        float most = max(g.r, max(g.g, g.b));
        // (A picture in it alone is drawn where nothing gives too.)
        bool whole = m.along > .5;
        if (most <= .004 && !whole) return float4(0., 0., 0., 0.);
        float2 way = wind_way(u * m.wind.size, g, m.wind.time) * m.wind.strength * m.wind.at.zw / m.wind.size;
        float4 c = mix_sharp(input.position.xy - way, m.from_at, m.from_cut);
        if (c.a <= .0005) return float4(0., 0., 0., 0.);
        // (It comes in where it has hardly moved yet: no edge to see.)
        return float4(c.rgb / c.a, c.a * (whole ? 1. : smoothstep(.004, .03, most)) * m.opacity * mask_fade(input.position.y, m.content_mask.fade));
    }
    float2 off = input.position.xy - m.pivot;
    float2 at = m.turn.x == 0. ? input.position.xy : m.pivot + float2(off.x * m.turn.y + off.y * m.turn.x, off.y * m.turn.y - off.x * m.turn.x);
    float2 way = mix_way(at, m);
    float4 a = mix_part(t_sprite, at, at - way * m.along, m.from_at, m.from_cut, m.flush);
    float4 b = mix_part(t_to, at, at + way * (1. - m.along), m.to_at, m.to_cut, m.flush);
    float4 c = lerp(a, b, m.share);
    if (c.a <= .0005) return float4(0., 0., 0., 0.);
    return float4(c.rgb / c.a, c.a * m.opacity * mask_fade(input.position.y, m.content_mask.fade));
}
