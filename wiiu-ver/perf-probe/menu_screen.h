/* Two software-drawn pictures on screen, one at each display's own
 * resolution: the menus (run_menu) and the "get from PC" screens
 * (from_pc.h) draw into the textures and present them. */
#pragma once

typedef struct {
    WHBGfxShaderGroup shader;
    /* 0: the TV (1920x1080); 1: the GamePad (854x480). */
    GX2Texture tex[2];
    GX2Sampler sampler;
    uint32_t sampler_location;
    GX2RBuffer pos, attr;
} MenuScreen;

/* `first`: GX2 is not running yet. */
static void menu_screen_open(MenuScreen *m, int first) {
    memset(m, 0, sizeof(*m));
    startup_checkpoint("Menu: initializing GX2...");
    if (first && !WHBGfxInit()) OSFatal("Menu: GX2 initialization failed");
    if (first) {
        /* WHBLogConsoleFree calls OSScreenShutdown, which disables the
         * hardware display outputs. Restore them after GX2 owns its buffers;
         * swap/flip progress alone does not prove that output is enabled. */
        OSScreenEnableEx(SCREEN_TV, TRUE);
        OSScreenEnableEx(SCREEN_DRC, TRUE);
        startup_checkpoint("Display handoff: TV and GamePad re-enabled after console shutdown");
    }
    startup_checkpoint("Menu: GX2 initialized; loading shader...");
    if (!WHBGfxLoadGFDShaderGroup(&m->shader, 0, c2_menu_shader)
        || !WHBGfxInitShaderAttribute(&m->shader, "aPosition", 0, 0, GX2_ATTRIB_FORMAT_FLOAT_32_32_32_32)
        || !WHBGfxInitShaderAttribute(&m->shader, "aTexLight", 1, 0, GX2_ATTRIB_FORMAT_FLOAT_32_32_32_32)
        || !WHBGfxInitFetchShader(&m->shader)) OSFatal("Menu: graphics setup failed");
    startup_checkpoint("Menu: shader setup PASS; allocating textures...");
    menu_texture(&m->tex[0], 1920, 1080); menu_texture(&m->tex[1], 854, 480);
    GX2InitSampler(&m->sampler, GX2_TEX_CLAMP_MODE_CLAMP, GX2_TEX_XY_FILTER_MODE_LINEAR);
    m->sampler_location = m->shader.pixelShader->samplerVars[0].location;
    GX2RBuffer template = {0};
    template.flags = GX2R_RESOURCE_BIND_VERTEX_BUFFER | GX2R_RESOURCE_USAGE_CPU_WRITE | GX2R_RESOURCE_USAGE_GPU_READ;
    template.elemSize = 4*sizeof(float); template.elemCount = 6;
    const float mv[24] = {-1,1,0,1, 1,1,0,1, 1,-1,0,1, -1,1,0,1, 1,-1,0,1, -1,-1,0,1};
    const float ma[24] = {0,0,1,0, 1,0,1,0, 1,1,1,0, 0,0,1,0, 1,1,1,0, 0,1,1,0};
    init_quad(&m->pos, &m->attr, &template, mv, ma);
}

/* One frame of both displays; waits for the previous one. */
static void menu_screen_present(MenuScreen *m) {
    WHBGfxBeginRender();
    for (int display = 0; display < 2; ++display) {
        if (display == 0) WHBGfxBeginRenderTV(); else WHBGfxBeginRenderDRC();
        WHBGfxClearColor(0.06f, 0.09f, 0.06f, 1.0f);
        GX2SetDepthOnlyControl(FALSE, FALSE, GX2_COMPARE_FUNC_ALWAYS);
        /* Set output state explicitly rather than inheriting it from the
         * console/loader context on hardware. Blending is disabled. */
        GX2SetColorControl(GX2_LOGIC_OP_COPY, 0, FALSE, TRUE);
        GX2SetTargetChannelMasks(GX2_CHANNEL_MASK_RGBA, 0, 0, 0, 0, 0, 0, 0);
        GX2SetCullOnlyControl(GX2_FRONT_FACE_CCW, FALSE, FALSE); GX2SetShaderMode(GX2_SHADER_MODE_UNIFORM_REGISTER);
        GX2SetPixelTexture(&m->tex[display], m->sampler_location); GX2SetPixelSampler(&m->sampler, m->sampler_location);
        GX2SetFetchShader(&m->shader.fetchShader); GX2SetVertexShader(m->shader.vertexShader); GX2SetPixelShader(m->shader.pixelShader);
        GX2RSetAttributeBuffer(&m->pos, 0, m->pos.elemSize, 0); GX2RSetAttributeBuffer(&m->attr, 1, m->attr.elemSize, 0);
        GX2DrawEx(GX2_PRIMITIVE_MODE_TRIANGLES, 6, 0, 1);
        if (display == 0) WHBGfxFinishRenderTV(); else WHBGfxFinishRenderDRC();
    }
    WHBGfxFinishRender();
}

static void menu_screen_close(MenuScreen *m) {
    GX2RDestroyBufferEx(&m->pos, 0); GX2RDestroyBufferEx(&m->attr, 0);
    free(m->tex[0].surface.image); free(m->tex[1].surface.image);
    WHBGfxFreeShaderGroup(&m->shader);
}
