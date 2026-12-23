# Climbing AI technology review

Technology stack options for a camera-first climbing application: on-device
inference, GPU compute, application shells, vision models, 3D reconstruction,
and the server side.

Compiled 2026-12-23.

## 1. Scope and method

The review covers capture on a phone, computer vision on the device and on
a server, 3D reconstruction of a wall, and the service behind it. The options
are compared for a phone-first application that requires on-device processing
and targets multiple execution environments.

- **Sources.** Standards bodies (W3C, Khronos), vendor documentation (Apple,
  Google, Qualcomm, NVIDIA), repository release notes and LICENSE files,
  package registries (PyPI, npm, crates.io, pub.dev), caniuse data, model cards,
  and price lists.
- **No benchmarks were run.** Performance numbers come from vendor pages,
  published papers, public issue reports and repository demonstrations. Device
  and measurement contexts differ between sources.
- **Currency.** Version status reflects December 2026.
- **Terms.** NPU: neural processing unit. ANE: Apple Neural Engine. QNN: the
  Qualcomm neural network API. ORT: ONNX Runtime. PWA: progressive web app.
  VIO: visual-inertial odometry. SfM: structure from motion. MVS: multi-view
  stereo. 3DGS: 3D Gaussian splatting. FFI: foreign function interface. ToF:
  time of flight. VPS: visual positioning service. 6DoF: six degrees of
  freedom. SLAM: simultaneous localisation and mapping. RANSAC: random sample
  consensus. XNNPACK: a CPU inference library. NNAPI: Android neural networks
  API. LTS: long-term support. EULA: end-user licence agreement.

## 2. Where each stage can run

| Stage | Computation | Device today | Server option |
| --- | --- | --- | --- |
| Camera pose, frame alignment | Feature matching or learned keypoints with RANSAC homography, or ARKit/ARCore poses | HomoNav learned keypoints: 25-30 FPS in the focused tracking pass on a Galaxy S26 Ultra ([paper](https://arxiv.org/abs/2612.04993)) | COLMAP ([Slama, 2025](literature.md)) or VGGT; MASt3R and DUSt3R match a new photo to a stored map |
| Hold detection | One detector pass | 2.124-3.8 ms per frame on NPU (section 4) | Same detector on CPU or GPU |
| Hold segmentation | Promptable segmentation | MobileSAM and EdgeTAM have published Pixel 8a CPU latency (section 4) | SAM 3 on GPU |
| Human pose | Landmark model | 0.305-4.0 ms per pose model on NPU; 44.53 ms on CPU and 79.09 ms on GPU on a Pixel 11 Pro XL (section 4) | Same models on a server GPU |
| Hold usage | Pose, hold boxes, temporal model | No published measurement from a phone | Same temporal model on CPU or GPU |
| Wall mesh | ARKit scene mesh, or multi-view reconstruction | ARKit mesh requires LiDAR; an Android COLMAP/OpenMVS container port exists | VGGT: 0.14 s for 10 frames on an H100 |
| Depth | LiDAR, ARCore depth, monocular model | Depth Anything V2 Small (Core ML F16, 518x396): 31.10 ms on iPhone 12 Pro Max Neural Engine. Converted and measured by the Hugging Face team ([model card](https://huggingface.co/apple/coreml-depth-anything-v2-small)) | Depth Pro on GPU |
| Grade | Model over the hold list (sequence, transformer, graph), vision model over the wall image, geometry over hold shape, stance-graph cost model (Celik, 2022), or statistics over ascent records (literature.md) | No published measurement from a phone | Same models on a server GPU; accuracy in literature.md |
| Beta planning | Search over a stance graph or a move sequence (beam, Dijkstra, k-shortest paths) with a static-equilibrium check | No published measurement from a phone | Stance-graph planners exist for robots; no climbing result |
| Physics simulation | Simulated climber or robot: RL policy, trajectory optimisation | No published measurement from a phone | MuJoCo, Drake, Isaac Sim, PyBullet on a desktop GPU; no route-level difficulty result |

The measurements are reported in more detail in sections 4 and 7.

Grade and beta planning share one method family: a stance graph with a
static-equilibrium check and an edge cost model gives a feasible sequence (beta)
and a difficulty score from the same graph (Celik, 2022; literature.md). Physics
simulation of a climber exists as research prototypes in MuJoCo, Drake, Isaac
Sim and PyBullet; none reports route-level difficulty, and no dyno feasibility
model was found (literature.md section 10).

## 3. GPU compute and graphics

| Option | What it gives | Status in 2026 | Licence | Limits | Source |
| --- | --- | --- | --- | --- | --- |
| WebGPU and WGSL | GPU render and compute in the browser | W3C Candidate Recommendation Draft, 16 Nov 2026; Chrome 113, Safari 26, Firefox partial | W3C document licence | Spec defaults: 128 MiB per storage buffer binding, 256 MiB buffer, 16 KiB workgroup storage, 256 invocations per workgroup; `shader-f16` is optional, and per-phone support is undocumented | https://www.w3.org/TR/webgpu/ |
| WebGPU in Chrome and Edge (Dawn) | Widest implementation | Desktop, Android 12+; Intel Gen12+ from Chrome 144 and NVIDIA Wayland from Chrome 147 on Linux | BSD-3-Clause (Dawn) | Support on Linux depends on hardware and drivers | https://github.com/gpuweb/gpuweb/wiki/Implementation-Status |
| WebGPU in Safari 26 | On by default | macOS 26, iOS 26, iPadOS 26, visionOS 26 | Proprietary | caniuse marks desktop Safari partial: on by default on macOS 26 Tahoe only | https://webkit.org/blog/16993/webkit-features-for-safari-26-0/ |
| WebGPU in Firefox | Built on wgpu | Partial: Windows 141; Apple Silicon on supported macOS from Firefox 147; Android behind a flag | MPL-2.0 | Platform rollout incomplete | https://github.com/gpuweb/gpuweb/wiki/Implementation-Status |
| WebGL2 | Fallback render API | All major browsers | Khronos spec | No compute shader stage | https://caniuse.com/webgl2 |
| WebNN | Browser API over OS inference backends | W3C Candidate Recommendation Draft, 20 Nov 2026; Chrome status still "Proposed" | W3C spec | Not shipped by default | https://www.w3.org/TR/webnn/ |
| WASM SIMD and threads | Portable vector and thread support | Wide: Chrome 91, Firefox 89, Safari 16.4 for SIMD | W3C | Threads need COOP/COEP headers | https://caniuse.com/wasm-simd |
| WASM GC | Managed objects for GC languages | Chrome 119, Firefox 120; no Safari entry in caniuse | W3C | Not a compute feature | https://caniuse.com/wasm-gc |
| WASI 0.3 and component model | System interface outside browsers | Launched 11 Jun 2026 | Component-model work, Apache-2.0 in Bytecode Alliance | Native embedding only | https://bytecodealliance.org/articles/WASI-0.3 |
| Metal and Metal 4 | Apple GPU API with compute and ML interop | Mature; Metal 4 adds ML integration | Proprietary (Apple SDK) | Apple platforms only | https://developer.apple.com/metal/ |
| Vulkan 1.4 | Cross-platform graphics and compute | Released 3 Dec 2024 | Apache-2.0 (spec and headers) | iOS needs MoltenVK | https://www.khronos.org/news/press/khronos-streamlines-development-and-deployment-of-gpu-accelerated-applications-with-vulkan-1.4 |
| SPIR-V | Portable shader and kernel intermediate representation | 1.6 (Dec 2021; revision 2, Jun 2022) | Khronos | Needs a consumer: Vulkan, OpenCL, SYCL or a translator | https://registry.khronos.org/SPIR-V/ |
| Slang | Shading language with back ends to SPIR-V, HLSL, Metal, CUDA and WGSL | v2026.24.2, 18 Dec 2026 | Apache-2.0 with LLVM exception | Compiles to an existing GPU API; not a runtime | https://github.com/shader-slang/slang |
| OpenGL ES | Mobile legacy render API | Legacy; 3.1+ has compute | Khronos spec | Small compute ecosystem | https://www.khronos.org/opengles/ |
| Direct3D 12 | Windows render and compute | Mature | Proprietary | Windows only | https://learn.microsoft.com/en-us/windows/win32/direct3d12/direct3d-12-graphics |
| wgpu (Rust) | One WebGPU-style API over Vulkan, Metal, D3D12, OpenGL and wasm | 31.0.1, 5 Dec 2026 | Apache-2.0 or MIT | Mobile needs platform glue | https://github.com/gfx-rs/wgpu |
| Dawn | Google's C++ WebGPU implementation | Active; used by Chrome and React Native WebGPU | BSD-3-Clause | C++ build size | https://github.com/google/dawn |
| wgpu-native | C bindings for wgpu | Tag v29.0.1.1 | Apache-2.0 | C API only | https://github.com/gfx-rs/wgpu-native |
| bgfx | Render and compute library with several backends, including WebGPU through Dawn | Mature | BSD-2-Clause | Public dispatch and compute-buffer APIs | https://github.com/bkaradzic/bgfx |
| SDL3 GPU | Cross-platform GPU API | Shipped in SDL3, release-3.4.22 | Zlib | Smaller ecosystem | https://wiki.libsdl.org/SDL3/CategoryGPU |
| MoltenVK | Vulkan subset on Metal | v1.4.2 | Apache-2.0 | Subset of Vulkan | https://github.com/KhronosGroup/MoltenVK |
| CUDA | NVIDIA compute for ML kernels | CUDA 13.5 Update 1 | Proprietary (NVIDIA EULA) | Server only | https://docs.nvidia.com/cuda/cuda-toolkit-release-notes/index.html |
| ROCm | AMD GPU compute | rocm-7.14.0, July 2026 | MIT | Server only | https://github.com/ROCm/ROCm |
| Metal Performance Shaders | Apple GPU kernels | Part of the OS | Proprietary | Apple platforms only | https://developer.apple.com/documentation/metalperformanceshaders |
| Metal Performance Shaders Graph | Graph API over Metal Performance Shaders | Part of the OS | Proprietary | Apple platforms only | https://developer.apple.com/documentation/metalperformanceshadersgraph |
| OpenCL | Legacy compute standard | Legacy | Khronos | Not on iOS; limited driver support on Android | https://www.khronos.org/opencl/ |
| Mojo and MAX | Language plus kernel and serving stack | Mojo compiler open source since 18 August 2026, Apache-2.0 with LLVM exceptions; MAX under a separate licence | Separate licences per component | Targets Linux and macOS on NVIDIA and AMD; no iOS or Android target appeared in the system requirements | https://www.modular.com/blog/mojo-open-source ; https://max.modular.com/system-requirements/ |
| HIP | CUDA-like C++ API for AMD GPUs | Ships with ROCm; ROCm/HIP tag rocm-7.2.4, 29 May 2026 | MIT | AMD GPUs only | https://github.com/ROCm/HIP |
| SYCL 2020 | Single-source C++ for CPU, GPU and other accelerators | Rev 9; AdaptiveCpp v26.10.0, 21 Dec 2026 | Khronos specification; AdaptiveCpp BSD-2-Clause | Needs an implementation and a back end for the target device | https://www.khronos.org/sycl/ ; https://github.com/AdaptiveCpp/AdaptiveCpp |
| OpenMP 6.1 | Directive-based parallel loops with target offload | OpenMP 6.1 API specification | OpenMP specification | Device offload depends on the compiler and the hardware | https://www.openmp.org/specifications/ |
| Triton | Python DSL that compiles kernels through MLIR for NVIDIA and AMD GPUs | v3.9.0, 27 Oct 2026 | MIT | NVIDIA and AMD back ends only | https://github.com/triton-lang/triton |
| Taichi | Python-embedded DSL with CPU, CUDA, Vulkan, Metal and OpenGL back ends | v1.7.4, 31 Jul 2025 | Apache-2.0 | Last release July 2025 | https://github.com/taichi-dev/taichi |
| CuPy | NumPy-compatible arrays and kernels on GPU | v14.3.0, 17 Dec 2026 | MIT | CUDA and ROCm back ends; no mobile back end | https://github.com/cupy/cupy |
| Kokkos | C++ performance-portability layer over CUDA, HIP, SYCL, OpenMP and serial | 5.3.1, 3 Dec 2026 | Apache-2.0 with LLVM exceptions | HPC kernel abstractions; no graphics API back end | https://github.com/kokkos/kokkos |
| Alpaka | C++ thread and block mapping over serial, OpenMP, TBB, CUDA, HIP and SYCL | 3.0.0, 26 Oct 2026 | MPL-2.0 | No graphics API back end | https://github.com/alpaka-group/alpaka |
| Kompute | C++ framework for Vulkan compute | v0.9.0, 20 Jan 2024 | Apache-2.0 | Vulkan only; last release January 2024 | https://github.com/KomputeProject/kompute |
| Apache TVM | Compiler from ML frameworks to CPU, GPU and accelerators | v0.27.0, 29 Sep 2026 | Apache-2.0 | Compiler stack with its own IR; models are converted | https://github.com/apache/tvm |
| IREE | MLIR-based compiler and runtime from StableHLO or TOSA to CPU and GPU | v3.15.0, 14 Dec 2026 | Apache-2.0 with LLVM exceptions | LF AI & Data sandbox project built on MLIR | https://github.com/iree-org/iree |
| MLIR | Compiler infrastructure and dialect framework | Shipped with LLVM 23.1.8, 15 Dec 2026 | Apache-2.0 with LLVM exceptions | Infrastructure: dialects and passes come from the project that uses it | https://mlir.llvm.org/ |
| OpenXLA and StableHLO | Compiler for JAX, TensorFlow and PyTorch/XLA, with the StableHLO dialect | StableHLO v1.0.0, 14 May 2024; PyTorch/XLA v2.9.0, 17 Nov 2025 | Apache-2.0 | Back ends for server CPU, GPU and TPU | https://github.com/openxla/xla ; https://github.com/openxla/stablehlo |
| Torch-MLIR | PyTorch models lowered to MLIR dialects | v20261101, 1 Nov 2026 | Apache-2.0 with LLVM exceptions | Front end only; needs a back end such as IREE | https://github.com/llvm/torch-mlir |
| ONNX-MLIR | ONNX graphs compiled through MLIR to libraries and bytecode | v0.5.1.3, 21 Dec 2026 | Apache-2.0 | ONNX input; CPU targets with a small runtime | https://github.com/onnx/onnx-mlir |
| rocMLIR | MLIR-based GEMM and convolution kernels for AMD GPUs | rocm-7.2.2, 14 Apr 2026 | Apache-2.0 with LLVM exceptions | AMD GPUs only | https://github.com/ROCm/rocMLIR |
| Buddy-MLIR | MLIR-based compiler framework from DSLs to domain-specific architectures | v0.1.11, 7 Dec 2026 | Apache-2.0 | Research framework | https://github.com/buddy-compiler/buddy-mlir |

**WebGPU reach.** [caniuse](https://caniuse.com/webgpu) reports 86.74% full
support and 1.72% partial support, for 88.46% total. WebGL2 therefore cannot
supply a GPU-compute fallback.

**Shared GPU device.** React Native WebGPU 0.30.0 and React Native Skia 3.15
share Dawn and document zero-copy movement of devices and textures between the
libraries ([integration](https://wcandillon.github.io/react-native-webgpu/docs/integrations/react-native-skia),
[Skia WebGPU](https://wcandillon.github.io/react-native-skia/docs/webgpu)).
Their Dawn versions must match; the documented version table pairs 3.15 with
0.30. Flutter's `flutter_gpu` offers compute dispatch but is not a stable
package.

**IREE as a portable compute layer.** Its tensor and dataflow programs can run
operations around inference: image and mask processing, geometric warps, depth
projection, point-cloud transforms and other dense numerical work. IREE targets
Vulkan 1.3 devices on Android and provides a Metal 3 driver for A13+ and M1+
Apple devices. The Metal deployment guide is still a placeholder (see the
[Vulkan guide](https://iree.dev/guides/deployment-configurations/gpu-vulkan/)
and [Metal HAL design](https://github.com/iree-org/iree/blob/main/docs/website/docs/developers/design-docs/metal-hal-driver.md)).

For WebGPU, IREE lowers MLIR through SPIR-V to WGSL; that path is present in
v3.15.0, but its sample describes a "first bring-up checkpoint", so browser GPU
support is early ([sample](https://github.com/iree-org/iree/blob/main/samples/webgpu/hello_world/README.md)).
WebAssembly runtime support is limited to some configurations. These GPU paths
do not expose vendor NPU stacks. Irregular graph search, sparse solvers, camera
capture, AR tracking, rendering and UI remain outside this compute model.

## 4. On-device inference runtimes

| Runtime | Hardware | Model format | Conversion from PyTorch | Licence | Source |
| --- | --- | --- | --- | --- | --- |
| Apple Core ML | CPU, GPU, Neural Engine; iOS, macOS | `.mlpackage` (ML Program) | `coremltools` 9.0 (10 Nov 2025); stable line has not moved since | BSD-3-Clause (tooling); OS framework proprietary | https://pypi.org/pypi/coremltools/json |
| Apple Core AI | CPU, GPU, ANE; iOS and macOS 27 | `.aimodel` | `coreai-torch` 0.4.4 (18 Nov 2026) | BSD-3-Clause (package); closed runtime terms not published | https://pypi.org/project/coreai-torch/ |
| Google LiteRT | CPU, GPU (ML Drift), NPU through `CompiledModel` | `.tflite` | `litert-torch` 0.12.0 (22 Dec 2026), renamed from `ai-edge-torch` | Apache-2.0 | https://pypi.org/project/litert-torch/ |
| ONNX Runtime | CPU, XNNPACK, NNAPI (deprecated), Core ML (ANE selectable), QNN | `.onnx`, `.ort` | ONNX export | MIT | https://github.com/microsoft/onnxruntime |
| PyTorch ExecuTorch | XNNPACK, Core ML, Vulkan, QNN, Ethos-U; iOS and Android | `.pte` | `torch.export` plus a backend partitioner | BSD-3-Clause | https://github.com/pytorch/executorch |
| MediaPipe Tasks | CPU and GPU; NPU through the LiteRT runtime | `.task` bundles | Package a `.tflite` into a task | Apache-2.0 | https://github.com/google-ai-edge/mediapipe |
| NCNN | CPU and Vulkan GPU; no NPU backend | `.param`, `.bin` | `pnnx` | BSD-3-Clause | https://github.com/Tencent/ncnn |
| MNN | CPU, OpenCL, Metal, Hexagon NPU from 3.6.1 | `.mnn` | Provided converters | Apache-2.0 in the repository; PyPI metadata says BSD-3, a mismatch between repository and PyPI | https://github.com/alibaba/MNN |
| Qualcomm AI Engine Direct (QAIRT) | Snapdragon Hexagon NPU | QNN context binary | AI Hub Workbench, QAIRT 2.53.0 | Proprietary | https://workbench.aihub.qualcomm.com/docs/hub/release_notes.html |
| Paddle Lite | CPU and OpenCL | Paddle format | Through ONNX | Apache-2.0 | https://github.com/PaddlePaddle/Paddle-Lite |

**Reported latency.** Values are per inference, in milliseconds. Devices and
measurement contexts differ between rows. Depth Anything V2 Small in section
2 provides the only sourced iOS inference measurement in this review.

| Task | Device | NPU | GPU | CPU |
| --- | --- | --- | --- | --- |
| YOLOX small detector | Snapdragon 7 Gen 4 | 2.72 ms (QNN float16) | not given | not given |
| YOLOv8-N detection | Snapdragon 7 Gen 4 | 2.124 ms (QNN w8a16) | not given | not given |
| MediaPipe Pose detector and landmark | Snapdragon 7 Gen 4 | 0.400 ms + 0.305 ms = 0.705 ms, derived sum (TFLITE w8a8) | not given | not given |
| MediaPipe Pose Landmarker Heavy | Pixel 11 Pro XL | not reported | 79.09 ms (OpenCL) | 44.53 ms (XNNPACK) |
| YOLO26n detection | Snapdragon 8 Elite Gen 5 | 3.8 ms | 10.6 ms | 15.2 ms |
| YOLO26-Pose | Snapdragon 8 Elite Gen 5 | 4.0 ms | 10.0 ms | 16.1 ms |

eftfu
LiteRT benchmark](https://docs.ultralytics.com/integrations/litert) for Xiaomi
17 (Snapdragon 8 Elite Gen 5), and a [user-submitted Google Issue Tracker
report](https://issuetracker.google.com/issues/592946486) for Pixel 11 Pro XL.
Warm-start and precision details differ per row.

- Two YOLO26 vendor results on Snapdragon 8 Elite Gen 5 give 2.5-2.8 times lower
  latency on NPU than on GPU.
- On Tensor G5, the EdgeTPU service refuses on-device model compilation for
  apps outside its allowlist, with a CPU fallback. Precompiled Tensor models
  from the same app can run on the NPU ([LiteRT issue
  #11251](https://github.com/google-ai-edge/LiteRT/issues/11251)).
- ExecuTorch 1.6.0 lists MediaTek as unsupported pending a Python 3.11+
  NeuroPilot converter ([release
  notes](https://github.com/pytorch/executorch/releases/tag/v1.6.0)).
- An ExecuTorch XNNPACK demo on Pixel 8a measured MobileSAM at 1186 ms for the
  encoder and 146 ms for the decoder, and EdgeTAM at 516 ms for the encoder and
  217 ms for the decoder ([demo
  results](https://github.com/john-rocky/executorch-samples/blob/main/etsam-demo/README.md)).
  The encoder runs once per image and the decoder once per tap.

## 5. Application shells and shared code

| Option | Access to camera and GPU | ML on device | Status 2026 | Licence | Notes |
| --- | --- | --- | --- | --- | --- |
| Swift and SwiftUI | AVFoundation, Metal, Core ML | Direct access to AVFoundation, Metal and Core ML | [iOS 27](https://developer.apple.com/ios/ios27/) | Proprietary SDK | One platform |
| Kotlin and Jetpack Compose | CameraX, Vulkan and GL, LiteRT | Direct access to CameraX, Vulkan and LiteRT | [Android 17](https://developer.android.com/about/versions/17), [Kotlin 2.5.0](https://github.com/JetBrains/kotlin/releases/tag/v2.5.0) | Apache-2.0 | One platform |
| Flutter | Camera plugin copies frames to Dart; Impeller renderer | Through FFI to LiteRT, ORT or platform APIs | [3.50.4](https://github.com/flutter/flutter/releases/tag/3.50.4) (21 Dec 2026); `flutter_gpu` experimental | BSD-3-Clause | Frame copies cost CPU; GPU path is not API-stable |
| React Native, New Architecture | [VisionCamera 5.2.5](https://github.com/margelo/react-native-vision-camera/releases/tag/v5.2.5) with native frame output; [react-native-skia 3.15](https://github.com/wcandillon/react-native-skia/releases/tag/v3.15.0) on Dawn; [react-native-webgpu 0.30.0](https://github.com/wcandillon/react-native-webgpu/releases/tag/v0.30.0) | Through native modules | [RN 0.89.1](https://github.com/react/react-native/releases/tag/v0.89.1) (15 Dec 2026), [Expo SDK 58](https://docs.expo.dev/versions/v58.0.0/) | MIT | Zero-copy frames on iOS; some Android devices cannot import camera frames |
| Kotlin Multiplatform with Compose Multiplatform | Platform APIs per target | Native per platform | [Compose Multiplatform 1.13.0](https://github.com/JetBrains/compose-multiplatform/releases/tag/v1.13.0) (1 Dec 2026) | Apache-2.0 | Shares logic and UI; compute still native |
| .NET MAUI | [CameraView v9](https://github.com/CommunityToolkit/Maui/releases/tag/9.0.0-camera) with frame analysis | Native per platform | [.NET 11](https://devblogs.microsoft.com/dotnet/announcing-dotnet-11/) (10 Nov 2026) | MIT | One frame at a time, frames skipped while busy |
| Unity | AR Foundation over ARKit and ARCore; compute shaders | [Unity Sentis 2.1](https://docs.unity3d.com/Packages/com.unity.sentis@2.1/manual/index.html) | [6000.7](https://unity.com/releases/editor/whats-new/6000.7) | Proprietary | Large binaries; engine overhead on every frame |
| Godot | Compute shaders; AR through community extensions | GDExtension | [4.8](https://github.com/godotengine/godot/releases/tag/4.8-stable) | MIT | No official AR foundation |
| Unreal Engine | Handheld AR template | Platform plugins | [5.8](https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-5-8-release-notes) | Proprietary | No binary-size or frame-overhead measurement was found |
| Progressive web app | `getUserMedia`, WebGPU, WASM | ONNX Runtime Web and MediaPipe Web | [WebGPU support](https://caniuse.com/webgpu) varies by browser | Browser APIs | Browser APIs rather than native frameworks |
| Shared core: C or C++, or Rust through uniffi | One library for all shells | Native code callable through FFI or generated bindings | [uniffi 0.33.0](https://github.com/mozilla/uniffi-rs/releases) | MPL-2.0 (uniffi, cbindgen) | Build and packaging work per platform |

## 6. Vision models and libraries

Licences below separate code from weights where they differ. The commercial
column records whether an artefact is available for commercial use, with
source-distribution obligations noted separately.

### 6.1 Detection

| Model | Licence, code and weights | Commercial | Mobile | Source |
| --- | --- | --- | --- | --- |
| Ultralytics YOLOv8, YOLO11, YOLO26 | AGPL-3.0 or Enterprise; this includes fine-tuned and custom-trained weights | Yes, with AGPL source obligations or an Enterprise licence | Yes, nano and small | https://www.ultralytics.com/license |
| YOLOX | Apache-2.0 | Yes | Yes | https://github.com/Megvii-BaseDetection/YOLOX |
| YOLOv6, YOLOv7, YOLOv9 | GPL-3.0 | Yes, with GPL source obligations | Yes | https://github.com/meituan/YOLOv6 ; https://github.com/WongKinYiu/yolov7 ; https://github.com/WongKinYiu/yolov9 |
| YOLOv10 | AGPL-3.0 | Yes, with AGPL source obligations | Yes | https://github.com/THU-MIG/yolov10 |
| YOLO-NAS | Apache-2.0 code; weights under a non-commercial Deci licence | Weights no; training from scratch possible | Yes | https://github.com/Deci-AI/super-gradients |
| RT-DETR | Apache-2.0 | Yes | Edge and desktop | https://github.com/PaddlePaddle/PaddleDetection |
| D-FINE | Apache-2.0; Objects365 checkpoints need a dataset review | Yes for plain checkpoints | Edge GPU | https://github.com/Peterande/D-FINE |
| RF-DETR | Apache-2.0 for Nano, Small, Medium, Large and the segmentation models; Atto, Femto, Pico, XL, 2XL and NAS under a Roboflow licence | Yes for the Apache variants | Nano and Small | https://github.com/roboflow/rf-detr |
| DETR, Deformable DETR | Apache-2.0 | Yes | Server | https://github.com/facebookresearch/detr |
| Grounding DINO, OWLv2 | Apache-2.0 | Yes | Server | https://huggingface.co/IDEA-Research/grounding-dino-base ; https://huggingface.co/google/owlv2-base-patch16-ensemble |
| Mask R-CNN through Detectron2 | Apache-2.0 | Yes | Server | https://github.com/facebookresearch/detectron2 |

### 6.2 Segmentation

| Model | Licence | Commercial | Mobile | Source |
| --- | --- | --- | --- | --- |
| SAM 1 | Apache-2.0 weights; SA-1B dataset is research-only | Weights yes, dataset no | ViT-H, ViT-L and ViT-B encoders; MobileSAM is the 9.66M variant | https://github.com/facebookresearch/segment-anything |
| SAM 2 and 2.1 | Apache-2.0 | Yes | Tiny variant is 38.9M parameters | https://github.com/facebookresearch/sam2 |
| SAM 3 and 3.1 | Custom SAM License dated 19 November 2025 | Yes with restrictions on redistribution | No: 860M parameters | https://github.com/facebookresearch/sam3/blob/main/LICENSE |
| EfficientSAM, MobileSAM | Apache-2.0 | Yes | Yes | https://github.com/yformer/EfficientSAM ; https://github.com/ChaoningZhang/MobileSAM |
| PicoSAM2 | Apache-2.0 | Yes | Yes, 1.2 MB quantised | https://github.com/pbonazzi/picosam2 |
| FastSAM | LICENSE says AGPL-3.0, README says Apache-2.0 | LICENSE is AGPL-3.0; the README disagrees | Yes | https://github.com/CASIA-IVA-Lab/FastSAM |
| Mask2Former | MIT code; official weights are CC-BY-NC-4.0 | Code yes, weights no | Server | https://github.com/facebookresearch/Mask2Former |

### 6.3 Pose and body models

| Model | Licence | Commercial | Mobile | Source |
| --- | --- | --- | --- | --- |
| MediaPipe Pose Landmarker | Apache-2.0 | Yes | Yes | https://github.com/google-ai-edge/mediapipe |
| RTMPose | Apache-2.0 | Yes | Yes; 70+ FPS reported on Snapdragon 865 | https://github.com/open-mmlab/mmpose |
| ViTPose | Apache-2.0 | Yes | Server GPU | https://github.com/ViTAE-Transformer/ViTPose |
| MoveNet | Apache-2.0 code; weight licence not shown on the current model page | Weights licence not shown on the current page | Yes | https://tfhub.dev/google/movenet/singlepose/lightning/3 |
| OpenPose | Academic non-commercial | No | Server | https://github.com/CMU-Perceptual-Computing-Lab/openpose/blob/master/LICENSE |
| Sapiens | CC-BY-NC-4.0 | No | No, 0.3B to 2B parameters | https://github.com/facebookresearch/sapiens |
| SMPL and SMPL-X | MPI non-commercial licence; commercial through Meshcapade | Only under a separate commercial licence | Not applicable | https://smpl-x.is.tue.mpg.de/modellicense.html |
| MHR | Apache-2.0 | Yes | Not applicable | https://github.com/facebookresearch/MHR |

### 6.4 Depth

| Model | Licence | Commercial | Mobile | Source |
| --- | --- | --- | --- | --- |
| Depth Pro | Code under an Apple licence; weights `apple-amlr`, non-commercial research | No | Server | https://huggingface.co/apple/DepthPro |
| Depth Anything V2 | Small Apache-2.0; Base and Large CC-BY-NC-4.0 | Only Small | Small fits a phone | https://huggingface.co/depth-anything/Depth-Anything-V2-Small-hf |
| Depth Anything 3 | Small and Base Apache-2.0; Large, Giant, Nested CC-BY-NC-4.0 | Only Small and Base | Small 0.08B | https://github.com/ByteDance-Seed/depth-anything-3 |
| MiDaS | MIT | Yes | Small variants | https://github.com/isl-org/MiDaS |
| ZoeDepth | MIT code; training data includes NYUv2 and KITTI | Yes per repository; dataset terms unclear | Server | https://github.com/isl-org/ZoeDepth |
| UniDepth | CC-BY-NC-4.0 | No | Server | https://github.com/lpiccinelli-eth/UniDepth |

### 6.5 Multi-view 3D reconstruction

| Model | Licence | Commercial | Hardware | Source |
| --- | --- | --- | --- | --- |
| VGGT | VGGT License v1 (29 July 2025) for code; original weights CC-BY-NC-4.0; a gated VGGT-1B-Commercial checkpoint exists | Only with the commercial checkpoint | 1.2B parameters; 0.14 s and 3.63 GB for 10 frames on an H100; 200 frames need 40.63 GB. No phone-latency measurement found | https://github.com/facebookresearch/vggt |
| MASt3R, DUSt3R, CUT3R | CC-BY-NC-SA-4.0 | No | Server GPU; 7-9 s for 10 frames | https://github.com/naver/mast3r ; https://github.com/naver/dust3r ; https://github.com/Cut3r/CUT3R |
| Fast3R | FAIR Noncommercial Research Licence | No | Server GPU; repository archived 2025 | https://github.com/facebookresearch/fast3r |
| COLMAP | New BSD | Yes | Server; an Android COLMAP/OpenMVS container port exists ([port](https://github.com/yeicor/colmap-openmvs-app)) | https://github.com/colmap/colmap |
| OpenMVG, AliceVision and Meshroom | MPL-2.0 | Yes, with MPL file obligations | Server | https://github.com/openMVG/openMVG ; https://github.com/alicevision/AliceVision ; https://github.com/alicevision/meshroom |
| 3D Gaussian Splatting, original | Inria and MPII research licence, non-commercial | No | Server GPU; 24 GB VRAM recommended | https://github.com/graphdeco-inria/gaussian-splatting |
| gsplat | Apache-2.0 | Yes | Server GPU | https://github.com/nerfstudio-project/gsplat |
| Nerfstudio, 3DGRUT | Apache-2.0 | Yes | Server GPU | https://github.com/nerfstudio-project/nerfstudio and https://github.com/nv-tlabs/3dgrut |

### 6.6 General libraries

[OpenCV 5.1](https://github.com/opencv/opencv) is Apache-2.0; [Kornia](https://github.com/kornia/kornia) is Apache-2.0;
[PyTorch](https://github.com/pytorch/pytorch) is BSD-3-Clause;
[ONNX](https://github.com/onnx/onnx) is Apache-2.0 and [ONNX Runtime](https://github.com/microsoft/onnxruntime) MIT;
[Open3D](https://github.com/isl-org/Open3D) MIT; [PyTorch3D](https://github.com/facebookresearch/pytorch3d) BSD-3-Clause;
[GTSAM](https://github.com/borglab/gtsam) BSD-3-Clause; [Ceres Solver](https://github.com/ceres-solver/ceres-solver) BSD-3-Clause;
[Eigen](https://gitlab.com/libeigen/eigen) MPL-2.0; [Hugging Face Transformers](https://github.com/huggingface/transformers)
and [timm](https://github.com/huggingface/pytorch-image-models) Apache-2.0.

## 7. 3D reconstruction, depth and camera tracking

| Option | What it gives | Accuracy or limits | Licence | Status |
| --- | --- | --- | --- | --- |
| [ARKit world tracking](https://developer.apple.com/documentation/arkit/arworldtrackingconfiguration) | 6DoF device pose, planes, anchors | Cross-session relocalisation requires a saved world map | Apple SDK | Current, [iOS 27](https://developer.apple.com/ios/ios27/) |
| [ARKit scene reconstruction](https://developer.apple.com/documentation/arkit/arworldtrackingconfiguration/scenereconstruction) | Mesh of the room | LiDAR-equipped iPhone Pro and iPad Pro models only | Apple SDK | Current |
| [ARKit scene depth (`ARDepthData`)](https://developer.apple.com/documentation/arkit/ardepthdata) | Metric depth map and confidence | No published accuracy figure | Apple SDK | Current |
| [ARWorldMap](https://developer.apple.com/documentation/arkit/arworldmap) | Save a map and relocalise across sessions | No published relocalisation error | Apple SDK | Current |
| [RealityKit Object Capture](https://developer.apple.com/documentation/realitykit/objectcaptureview) | On-device photogrammetry from a photo set | ObjectCaptureView on iOS; [PhotogrammetrySession](https://developer.apple.com/documentation/realitykit/photogrammetrysession) on macOS | Apple SDK | Current |
| [RoomPlan](https://developer.apple.com/documentation/roomplan) | Guided room scan to a parametric model | Room and furniture classes only | Apple SDK | Current |
| [ARCore Depth](https://developers.google.com/ar/develop/depth) | Depth from motion, merged with ToF where present | Documented range about 0.5 m to 5 m; needs movement; [over 85% of active devices](https://developers.google.com/ar/devices) as of November 2026 | Google SDK | Current, v1.58 |
| [ARCore Cloud Anchors and VPS](https://developers.google.com/ar/develop/cloud-anchors) | Persistent anchors across devices and sessions | ARCore API cloud endpoint; older endpoint unsupported since 31 August 2023 | Google SDK | Current |
| [ORB-SLAM3](https://github.com/UZ-SLAMLab/ORB_SLAM3) | Visual, visual-inertial and multi-map SLAM | No official mobile build; last master commit 10 February 2022 | GPL-3.0 | Stale |
| [OpenVINS](https://github.com/rpng/open_vins), [VINS-Mono](https://github.com/HKUST-Aerial-Robotics/VINS-Mono) | Visual-inertial odometry | No mobile parity; VINS-Mono is monocular | GPL-3.0 | Last push: OpenVINS November 2025, VINS-Mono August 2024 |
| [Basalt](https://gitlab.com/VladyslavUsenko/basalt) | VIO and mapping | Mobile support not documented in the repository | BSD-3-Clause | Active on GitLab |
| [COLMAP](https://github.com/colmap/colmap), [OpenMVG](https://github.com/openMVG/openMVG), [AliceVision](https://github.com/alicevision/AliceVision) | SfM and MVS | Desktop and server tools; a 2026 Android port runs COLMAP and OpenMVS in a PRoot container ([port](https://github.com/yeicor/colmap-openmvs-app)) | Permissive (see 6.5) | Active |
| [VGGT](https://github.com/facebookresearch/vggt), [MASt3R](https://github.com/naver/mast3r), [DUSt3R](https://github.com/naver/dust3r) | Learned multi-view geometry | Server GPU; see licences in 6.5 | Non-commercial, except VGGT with the commercial checkpoint | Preprints and repos |
| On-device Gaussian splatting | Training on a phone | PocketGS ([arXiv:2601.17354](https://arxiv.org/abs/2601.17354)): iPhone 15, 500 iterations in about 4 min, below 3 GB peak memory; Cross3DGS ([arXiv:2611.22240](https://arxiv.org/abs/2611.22240)): 2.4-3.2 h for full quality | Research code | 2026 preprints |
| Phone LiDAR | Depth measurement | Median absolute error 0.9-2.2 cm at 0-1 m, 1.6-4.8 cm at 2-3 m, 2.9-10.3 cm at 4-5 m, 19.7-53.5 cm at 5-7 m; 90th percentile 3-32 cm within 3 m ([arXiv:2611.30166](https://arxiv.org/abs/2611.30166)) | Apple SDK | 2026 study |
| Phone scanning apps | Full pipeline services | M3C2 deviation standard deviation 6-9 cm; 69-83% within 5 cm ([Askar and Sternberg, 2023](https://www.mdpi.com/2673-7418/3/4/30)) | Commercial | 2023 study |
| HomoNav learned-keypoint and RANSAC homography | Planar alignment | 25-30 FPS in the focused tracking pass on a Galaxy S26 Ultra ([arXiv:2612.04993](https://arxiv.org/abs/2612.04993)) | No code or code licence released with the preprint | 2026 preprint |

The phone-LiDAR study measured depth error, not reconstruction accuracy for
a climbing wall. The homography evidence covers planar alignment. The
measurements do not establish reconstruction accuracy for volumes, aretes or
overhangs.

## 8. Server side

| Option | Role | Status and licence | Notes |
| --- | --- | --- | --- |
| [FastAPI 0.168.4](https://github.com/fastapi/fastapi/releases/tag/0.168.4) | Python HTTP API | MIT | Upload and job endpoints |
| [Litestar 2.25.0](https://github.com/litestar-org/litestar/releases/tag/v2.25.0) | Python ASGI alternative | MIT | Smaller ecosystem |
| [Celery 5.7.0](https://github.com/celery/celery/releases/tag/v5.7.0), [RQ 3.1.0](https://github.com/rq/rq/releases/tag/v3.1) | Job queue | Celery BSD-3-Clause; RQ BSD-2-Clause | Needs a broker |
| [PyTorch 2.16.0](https://github.com/pytorch/pytorch/releases/tag/v2.16.0), [ONNX Runtime 1.32.0](https://github.com/microsoft/onnxruntime/releases/tag/v1.32.0), [TensorRT 11.5.0.63](https://docs.nvidia.com/deeplearning/tensorrt/latest/getting-started/release-notes-11/11.5.0.html) | Model runtimes | PyTorch BSD-3-Clause; ONNX Runtime MIT; TensorRT proprietary | TensorRT ties to NVIDIA |
| [Triton Inference Server 2.76.0](https://github.com/triton-inference-server/server/releases) | Model server | BSD-3-Clause | Adds model-server operations |
| [Ray Serve 2.61.0](https://github.com/ray-project/ray/releases/tag/ray-2.61.0), [BentoML 1.4.40](https://github.com/bentoml/BentoML/releases/tag/v1.4.40) | Serving orchestration | Apache-2.0 | Adds cluster concepts |
| [Modal](https://modal.com/pricing) | Per-second serverless GPU | L4 $0.000206/s, A100 80 GB $0.000747/s, H100 SXM5 $0.001192/s | No cold-start measurement is reported |
| [RunPod](https://www.runpod.io/pricing) | GPU pods and serverless | Pods: H100 PCIe $2.89/h; serverless: A100 $2.99/h, billed per second | Capacity varies |
| Replicate | Hosted model runs | A100 80 GB $0.0014/s ([pricing](https://replicate.com/pricing)) | Per-second billing |
| [Baseten](https://www.baseten.co/pricing/) | Dedicated inference | L4 $0.02833/min | Per-minute billing |
| [AWS EC2 GPU](https://aws.amazon.com/ec2/pricing/on-demand/) | Self-managed VMs | [g4dn.xlarge $0.526/h](https://instances.vantage.sh/aws/ec2/g4dn.xlarge), [g6.xlarge $0.8048/h](https://instances.vantage.sh/aws/ec2/g6.xlarge) | Own the operations |
| [Azure GPU](https://prices.azure.com/api/retail/prices?$filter=armSkuName%20eq%20%27Standard_NC24ads_A100_v4%27) | Self-managed VMs | NC24ads_A100_v4 $4.775/h in West Europe | Own the operations |
| [Hugging Face Inference Endpoints](https://huggingface.co/inference-endpoints/dedicated) | Managed endpoints | L4 $0.8/h, A100 $2.5/h | Hourly billing |
| [Fly.io GPU](https://community.fly.io/t/gpu-migration-fly-io-gpus-will-be-deprecated-as-of-july-31-2026/27110) | Retired | GPU Machines deprecated 31 July 2026 | Not available |
| [PostgreSQL 19](https://www.postgresql.org/docs/19/) and [PostGIS 3.7.0](https://github.com/postgis/postgis/releases/tag/3.7.0) | Relational data and spatial types | PostgreSQL licence; PostGIS GPL-2.0 | GPL matters only on redistribution |
| [SQLite 3.55.0](https://www.sqlite.org/), [SQLCipher](https://github.com/sqlcipher/sqlcipher) | Local relational store | SQLite public domain; SQLCipher CE BSD-style with attribution | Offline operation |
| [ElectricSQL](https://github.com/neondatabase/electric), [PowerSync](https://www.powersync.com/pricing) | Offline-first sync | Electric Apache-2.0; PowerSync Apache-2.0, cloud from $49/month | Electric syncs reads only |
| [Cloudflare R2](https://developers.cloudflare.com/r2/pricing/) | Object storage | No egress fee | Images and video |
| [Docker](https://docs.docker.com/engine/release-notes/), [Nix](https://github.com/NixOS/nix/releases/tag/2.36.1), [NixOS](https://github.com/NixOS/nixpkgs/releases/tag/26.05) | Packaging | Docker Engine 29.10.2; Nix 2.36.1, NixOS 26.05 | Nix helps reproduce the CUDA stack |

## 9. Licence map

| Group | What is in it | Main condition |
| --- | --- | --- |
| Permissive | YOLOX, RT-DETR, RF-DETR Apache variants, D-FINE, DETR, Detectron2, SAM 2, MobileSAM, EfficientSAM, PicoSAM2, MediaPipe, RTMPose, ViTPose, Depth Anything V2 Small, Depth Anything 3 Small and Base, MiDaS, COLMAP, gsplat, Nerfstudio, 3DGRUT, OpenCV, Kornia, Open3D, GTSAM, Ceres, MHR, Triton, Taichi, CuPy, Kompute, TVM, IREE, Kokkos, Slang, AdaptiveCpp, wgpu, Dawn, MLIR, OpenXLA, StableHLO, Torch-MLIR, ONNX-MLIR, rocMLIR, Buddy-MLIR | Permitted, with attribution where the licence asks |
| Weak copyleft | OpenMVG and AliceVision (MPL-2.0), Eigen (MPL-2.0), Alpaka (MPL-2.0) | Permitted; on distribution, the licence requires notices and the source of the MPL-covered files |
| AGPL-3.0 | Ultralytics YOLO and YOLOv10, FastSAM (LICENSE file) | Source obligations apply on distribution or network service; Ultralytics sells an enterprise licence, the others do not |
| GPL-3.0 | YOLOv6, YOLOv7, YOLOv9, ORB-SLAM3, OpenVINS, VINS-Mono | Source obligations apply to the distributed application |
| Non-commercial | MASt3R, DUSt3R, CUT3R, Fast3R, Depth Pro weights, VGGT-1B original weights, Depth Anything V2 Base and Large, Depth Anything 3 Large and Giant, Sapiens, UniDepth, YOLO-NAS weights, original 3DGS, SMPL and SMPL-X, SA-1B, OpenPose, Depth Anything 3 Nested | Non-commercial use only; some carry attribution and share-alike terms |
| Custom | SAM 3 (SAM License), VGGT License, Apple SDKs, NVIDIA TensorRT, Qualcomm QAIRT | Terms apply; SAM 3 permits commercial use with redistribution conditions |
| Dataset caveats | SA-1B research-only, COCO images keep their own licences, Objects365 checkpoints, NYUv2 and KITTI for ZoeDepth | A permissive model licence does not clear the images |
