cbuffer Params : register(b0) {
    uint frameW;
    uint frameH;
    uint tplW;
    uint tplH;
    uint regionX;
    uint regionY;
    uint regionW;
    uint regionH;
    float tplMean;
    float tplVar;
    uint pad0;
    uint pad1;
};

StructuredBuffer<float> Frame : register(t0);
StructuredBuffer<float> Tpl : register(t1);
RWStructuredBuffer<float> Scores : register(u0);

[numthreads(64, 1, 1)]
void main(uint3 tid : SV_DispatchThreadID) {
    uint cols = regionW - tplW + 1;
    uint rows = regionH - tplH + 1;
    uint idx = tid.x;
    if (idx >= cols * rows) {
        return;
    }
    uint ox = idx % cols;
    uint oy = idx / cols;

    float sum = 0.0;
    float sumSq = 0.0;
    float dotValue = 0.0;
    for (uint ty = 0; ty < tplH; ty++) {
        for (uint tx = 0; tx < tplW; tx++) {
            float v = Frame[(regionY + oy + ty) * frameW + (regionX + ox + tx)];
            float t = Tpl[ty * tplW + tx];
            sum += v;
            sumSq += v * v;
            dotValue += v * t;
        }
    }
    float n = (float)(tplW * tplH);
    float mean = sum / n;
    float var = sumSq / n - mean * mean;
    float denom = sqrt(max(var, 1e-8) * tplVar);
    Scores[idx] = denom > 0.0 ? (dotValue / n - mean * tplMean) / denom : 0.0;
}
