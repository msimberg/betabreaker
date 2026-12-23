# Climbing AI research review

Compiled 2026-12-21.

## 1. Scope and method

The review covers the stages of camera-based climbing route analysis: hold
detection, wall reconstruction, human motion capture, contact and force
measurement, grade estimation, route generation, beta planning, physics
simulation, plus the data sources, software and licences, including their
reported access and reuse terms. Most camera work targets indoor walls; grade
scales, logbook data and some datasets come from outdoor climbing and
competition settings.

- **Sources.** arXiv, CVPR/ICCV/ECCV/WACV and CVPR-workshop proceedings,
  journals (Sensors, Frontiers, MDPI, Springer, Wiley, IEEE), theses, dataset
  cards on Hugging Face and Kaggle, model cards, GitHub repositories, and
  company terms of service.
- **Verification.** Each numeric result was read from the primary source where
  that source was reachable: paper text, journal page, dataset card or
  repository. Where only an abstract, snippet or third party report was
  available, the Note column says so.
- **Not comparable.** Accuracy figures come from different boards, grade
  scales, label sources, splits and test sets. They are indications of what is
  achievable, not a single ranking.
- **Preprints.** arXiv identifiers from 2026 are preprints unless a venue is
  named.
- **Absence claims.** "Not found" means not found in this review, not proven
  absent. This is a narrative review, not a systematic one: it used a web search
  index in December 2026 across the source types listed above, with no query log
  and no formal screening protocol.

## 2. Where the field stands

| Area | Status | Main blocker | Section |
| --- | --- | --- | --- |
| Hold detection and segmentation | Working prototypes; two-gym evaluation | No cross-gym benchmark; no standard hold-type labels | 3 |
| Wall reconstruction | General tools available; no climbing-wall accuracy reported | No climbing benchmark; monocular scale ambiguity | 4 |
| Pose estimation | Pose detected in 93-99% of close-up frames; 33% indoor and 5% outdoor full frames | No articulated finger-joint pose | 5 |
| Hold-usage detection | 90.2% event F1 held out with given hold boxes; 79.9% on all videos | Reported failure mode: hand occlusion; needs hold boxes as input | 5 |
| Grade estimation | 54% exact on the MoonBoard | Label quality; no photo-to-grade result at scale | 7 |
| Route generation | Demonstrations exist | No evaluation standard, no grade targeting check | 8 |
| Beta planning | Robotics prototypes and student theses | One fitted move cost (Turedioglu, 2023); no validated feasibility model | 9 |
| Video with grade and hold usage | One small set on one board | 103 Kilter clips, grades, LED touch counts; no per-limb beta labels | 11 |

Two findings run through every section. Published prototypes or adjacent methods
exist for every stage, with uneven evaluation, but no source validates the chain
from a wall photo to a grade and a beta sequence against expert ground truth.
The scarcest asset is paired data. Board problems now carry hold boxes and
grades, and one small Kilter set pairs 103 climber videos with grades, but no
public set pairs gym-wall images with holds, a consensus grade and recorded
beta. The only public per-limb hold-usage annotations are 22 videos on one wall.

## 3. Hold detection, segmentation and hold properties

Hold detection works with fine-tuned YOLO detectors and SAM-based
segmentation. The two-gym evaluation in Slama (2025) reaches image mAP50 of 77.7
and 51.3, with no cross-gym test. The unresolved parts are
route membership, hold type, hold size and hold orientation. Route membership
by colour works on colour-coded gym routes and fails on adjacent routes of the
same colour, shared volumes, and mixed lighting. Hold type has no benchmark and
only small community datasets.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Slama, 2D-to-3D projection for gym mesh segmentation](https://tom.ggu.cz/thesis.pdf) | 2025, MSc thesis, Heidelberg University | COLMAP gym mesh; YOLO/SAM masks projected to 3D; holds merged into routes by colour plus distance. Image mAP50 77.7 and 51.3 on two gyms; route clustering ARI 0.978 and 0.982; 3D instance mAP50 75.9 and 66.0; 3D semantic mIoU 81.4 and 71.8; about 151 s per wall | Two gyms, tuned on the same data |
| [Indoor Climbing Hold and Route Segmentation](https://github.com/xiaoxiae/Indoor-Climbing-Hold-and-Route-Segmentation) | 2023, repository, GPL-3.0 | Hold segmentation plus same-colour route grouping; learned and classical methods compared | Course project, precursor to the thesis above |
| [Ekaireb et al., Computer Vision Based Indoor Rock Climbing Analysis](https://kastner.ucsd.edu/ryan/wp-content/uploads/sites/5/2022/06/admin/rock-climbing-coach.pdf) | 2022, report, UC San Diego | Hold detection mAP 96.3% from 53 annotated images; 11-class colour classifier 99.3% on 718 hold crops | One gym; chalky or wall-coloured holds fail; colour model splits and merges routes |
| [Cardenas, Semwal, Maher, Beta Caller](https://dspace.zcu.cz/items/93166bf5-1577-4bcf-b038-81577cdb542e) | 2024, Journal of WSCG 32(1-2) | YOLOv8 hold detection plus ViTPose; next limb and hold prediction at 80.08% accuracy; 4,100+ images from 250+ videos | Frames treated independently; no metric scale |
| [Vrzakova et al., Towards Automatic Object Detection and Activity Recognition in Indoor Climbing](https://doi.org/10.3390/s24196479) | 2024, Sensors 24(19):6479 | YOLOv5s on eye-tracker frames; classes hold and grasp; 320 annotated frames, 4 climbers; mAP@0.5 0.8131, mAP@0.5:0.95 0.473, precision 0.851, recall 0.721 | 0.8131 is the two-class overall mAP; no per-class figure is reported |
| [HoldLight](https://arxiv.org/abs/2610.13445) | 2026, ASSETS | Phone scan, server-side hold detection, same-colour route extraction, user correction, rule-based next-hold sequence. 12 blind and low-vision climbers | Glare forced manual route revision in 7 of 36 scans; adjacent same-colour routes caused false anchoring |
| [Andersson Polanik and Mohseni, YOLO vs edge detection for climbing-hold detection](https://www.diva-portal.org/smash/record.jsf?pid=diva2:1955778) | 2024, BSc thesis, Stockholm University | YOLO variants compared with edge and blob detection | Abstract only |
| [jwlarocque/yolov8n-freeclimbs-detect-2](https://huggingface.co/jwlarocque/yolov8n-freeclimbs-detect-2) | 2024, model card | Pretrained hold detector: precision 0.961, recall 0.942, mAP50 0.988, mAP50-95 0.889 | AGPL-3.0 inherited from the Ultralytics base model; training set not public |
| [samolego/yolo-holds](https://huggingface.co/samolego/yolo-holds) | 2026, model card | YOLO26n fine-tune for holds | AGPL-3.0; no metrics on the card |
| [Spaziani, Indoor Climbing Gym Hold Classification Dataset](https://www.kaggle.com/datasets/diegospaziani/indoor-climbing-gym-hold-classification-dataset) | 2025, dataset, CC BY-SA 4.0 | Real and synthetic hold images with six grip types (jug, crimp, pinch, slope, pocket, volume), YOLOv12 format | Small; labels not benchmarked |
| [Roboflow Universe, ClinbingHoldType](https://universe.roboflow.com/personal-9wu84/clinbingholdtype) | 2024, dataset and model | Hold-type classifier reported at 89.4% accuracy over about 5.7k images; classes named are crimp, foothold, jug, other, pinch and sloper | Community dataset, no paper |
| [Loghmani, George, Barati Farimani, Grasp-Taxonomy Conditioning as a Mode Switch for Dexterous Grasping of Climbing Holds](https://arxiv.org/abs/2611.12017) | 2026, arXiv:2611.12017 | 3D diffusion grasp model conditioned on a climbing hold taxonomy | Robotics grasp planning, not vision |
| [Soni, AI-Driven Route Mapping for Indoor Climbing](https://doi.org/10.1109/medcom67532.2025.11404880) | 2025, IEEE MEDCOM | Hold segmentation plus clustering for route identification; heuristics compared with deep learning | Paywalled; metadata only |
| [Ludford, Development of a climbing performance analysis tool using computer vision](https://doi.org/10.70156/1754-2383.1507) | 2024, The Plymouth Student Scientist | Gym-wide camera tool, 3,939-hold dataset; colour classification accuracy reaches 60-72% | Negative result on colour classification |
| [Cast, Martin-Gomez, Unberath, ClimbAR](https://doi.org/10.1109/vrw62533.2024.00194) | 2024, IEEE VRW | Open-source HoloLens 2 application to place virtual holds and plan routes; alignment accuracy measured | AR overlay reference |

**Not found:** a peer-reviewed hold-type or hold-orientation benchmark;
image-based detection of Kilter or Tension LED grids, except one hobby project
that aligns a camera to known LEDs (see section 12); a Mask R-CNN vs YOLO vs SAM
comparison beyond the thesis above.

## 4. Wall reconstruction, mapping and camera geometry

No climbing-specific NeRF or Gaussian-splatting paper was found. Camera-based
wall mapping appears only as the alignment and projection work listed below, not
as a scanning system. Reconstruction therefore uses general tools (COLMAP, VGGT,
MASt3R, DUSt3R). For a flat wall facet, a homography covers frame alignment,
perspective correction and the merging of detections across frames. Volumes,
aretes and hold depth break the planar assumption. Monocular reconstruction has
an unknown scale until a known dimension or a depth sensor fixes it, and camera
motion over a larger area needs SfM or visual SLAM.

Metric accuracy bounds from other domains: phone LiDAR scanning reaches an RMSE
of about 50 mm with a research prototype and 97-216 mm with commercial
applications. Projector-camera calibration reached millimetres with a fixed
projector and Kinect V2.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Forman, 3D Reconstruction of Indoor Boulders](https://hdl.handle.net/10467/115437) | 2024, BSc thesis, CTU Prague | Reconstruction from two images with LoFTR matching and classical SfM; a measuring application reports errors around 5% in several scenes and worse cases on low texture or poor images | Full text not retrievable; a per-scene error range could not be confirmed |
| [Slama, 2D-to-3D projection](https://tom.ggu.cz/thesis.pdf) | 2025, MSc thesis, Heidelberg University | Per-image masks projected onto a COLMAP mesh; 3D instance mAP50 75.9 and 66.0 | One scan per gym, so learned baselines overfit |
| [HoldLight](https://arxiv.org/abs/2610.13445) | 2026, ASSETS | Live camera frames aligned to a stored wall map with feature matching and RANSAC homography | No registration error given; same-colour neighbours cause false anchoring |
| [Uranishi et al., Projected Route Cues for Bouldering](https://arxiv.org/abs/2611.22093) | 2026, arXiv:2611.22093 | Projector plus Kinect V2, calibrated with horizontal and vertical Gray codes; 476 marks measured; reprojection error 5.64 +/- 2.95 mm, max 16 mm | Hold detection and sequence were hand-authored |
| [Abdelghany et al., Evaluating iPhone-Based 3D Scanning Applications](https://isprs-archives.copernicus.org/articles/XLIX-M-1-2026/1/2026/) | 2026, ISPRS Archives | Five iPhone 12 Pro applications against a Trimble X9 reference, 253 targets, heritage buildings: research prototype 49.8 mm RMSE, commercial 96.7, 103.4, 194.2, 216.2 mm | Not climbing; gives a realistic bound for phone LiDAR over about 5 m |
| [PointGrade](https://arxiv.org/abs/2609.17770) | 2026, arXiv:2609.17770 | All 2016 MoonBoard holds scanned with a laser scanner, decimated to 10k-triangle meshes, sampled to 1024-point clouds for a grading model | The only work found that uses scanned 3D hold shape |
| [VGGT-X](https://arxiv.org/abs/2509.25191) | 2025, arXiv:2509.25191 | Feed-forward VGGT poses replace COLMAP initialisation for Gaussian splatting; test PSNR 26.40 against 27.39 for COLMAP on MipNeRF360 | Not climbing; shows feed-forward poses still need refinement |
| [VGGT](https://arxiv.org/abs/2503.11651) | 2025, CVPR | Cameras, depth and point maps from one to hundreds of views in under a second | No climbing evaluation |
| [MASt3R](https://arxiv.org/abs/2406.09756) and [DUSt3R](https://arxiv.org/abs/2312.14132) | 2024 and 2023, ECCV and CVPR | Pose-free 3D matching and point-map regression | Relevant to localising a new photo against a stored wall map |
| [Depth Pro](https://arxiv.org/abs/2410.02073) | 2024, ICLR 2025 | Metric depth from one photo in about 0.3 s on a GPU | No wall evaluation; [Depth Anything V2](https://arxiv.org/abs/2406.09414) is the relative-depth alternative |
| [Panades i Closes, Interactive climbing wall using computer vision and real-time projection mapping](http://hdl.handle.net/10230/61499) | 2024, TFG, Universitat Pompeu Fabra | Projector plus uncalibrated phone camera; feature matching and automatic homography computation; setup in under 10 min | Close engineering analogue to projector-camera mapping |
| [ScoutDI, drone mapping of an indoor climbing facility](https://www.scoutdi.com/news/scout-137-drone-inspecting-indoor-climbing-facility-at-grip-sluppen/) | 2024, industry case study | Handheld and drone LiDAR SLAM producing one point cloud of a whole gym | Non-academic; no accuracy figures |
| [Bottaro et al., Rocktopo Sensing Mountains Summer School 2024](https://zenodo.org/records/13838949) | 2024, Zenodo dataset | Outdoor crag scanned by UAV photogrammetry and terrestrial laser scanning, with ICP alignment and route polylines | Only public climbing-wall photogrammetry dataset found; outdoor |

**General models relevant to these stages:** [SAM 2](https://arxiv.org/abs/2408.00714)
(2024, promptable image and video segmentation with memory),
[SAM 3](https://arxiv.org/abs/2511.16719) (2025, concept-prompted segmentation
and tracking), [DINOv3](https://arxiv.org/abs/2508.10104) (2025, dense features
for few-label classification and matching). None has a climbing evaluation.

## 5. Human pose, motion capture and hold usage

Body pose estimation works on climbing video in close-up or fixed-camera
framing. Full-frame video is much weaker: one 2025 study found a pose in 33% of
uncropped indoor frames and 5% outdoors. Other failure modes are unusual body
orientation, occlusion, and the fact that a pose model infers a hidden limb and
therefore marks a hold as used when it is not. Hold-usage detection reaches about
90% F1 when hold boxes are given, and drops under hand occlusion. Hand accuracy
is the weakest figure: one 2026 method reports 72.7% for hands overall.

The two motion-capture datasets (AscendMotion, CIMI4D) need LiDAR and a
pre-scanned wall. The video-only datasets below (The Way Up, SPEED21, PACT) do
not. Neither kind describes what a single phone camera can see.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Maschek and Schedl, The Way Up](https://arxiv.org/abs/2505.12854) | 2025, CVPR Workshops (CVsports) | 22 annotated videos, 10 participants, 940 hold usages (481 hands, 459 feet); hold-usage accuracy at tIoU>0 ViTPose-L 86.6%, MediaPipe 83.5%, YOLOv8-pose 75.3%; at tIoU>=0.5 they fall to 69.3%, 68.2%, 62.8% | One 8.5 m wall at 0 degrees; two routes (4c, 5a) |
| [Abu Bakar, Aftab, Hamza, Training-Free Hold-Usage Detection in Sport Climbing with Foundation Pose Models](https://arxiv.org/abs/2609.30026) | 2026, arXiv:2609.30026, AI2ML 2026 | Event F1 90.2% held out, 89.8% leave-one-participant-out, 79.9% on all 22 videos, 83.2% against 57.7% for YOLOv8-pose at tIoU>=0.5, hand F1 72.7%; uses frozen Sapiens-1B fingertip and toe keypoints | Hold boxes assumed given; preprint |
| [Ekaireb et al.](https://kastner.ucsd.edu/ryan/wp-content/uploads/sites/5/2022/06/admin/rock-climbing-coach.pdf) | 2022, report, UC San Diego | Hold detector, colour classifier and MediaPipe; overall RMSPE 0.266 on 16 videos | MediaPipe infers hidden limbs and marks holds as used falsely |
| [Michenthaler, Automated scoring in climbing competitions](https://repositum.tuwien.at/handle/20.500.12708/20091) | 2022, diploma thesis, TU Wien | Hold declared correctly 48.7% at 4K and 40.4% at 1080p | Holds marked by hand; a negative result |
| [Kunzler, Roder, Stocker, Wolf, Automated Video Assistant Referee in Lead Climbing](https://ciss-journal.org/article/view/12047) | 2025, Current Issues in Sport Science 10(2) | BlazePose found a pose in 5% of full-frame outdoor and 33% of full-frame indoor video, 99% and 93% on close-ups | Conference abstract |
| [Rimbot, Jaggi, Barba, Using Machine Learning for move sequence visualization and generation in climbing](https://arxiv.org/abs/2503.00458) | 2025, arXiv:2503.00458 | Three transformers on hold sequences; results inconclusive, token accuracy about 35% on one validation sequence, mostly padding tokens | 20 MoonBoard videos from a public playlist |
| [Yan et al., ClimbingCap](https://arxiv.org/abs/2503.21268) | 2025, CVPR | Dataset AscendMotion: 412k RGB, LiDAR and IMU frames, 22 climbers, 12 walls. Vertical-scene MPJPE 88.92 mm against 143.17 for WHAM and 124.60 for GVHMR; world-coordinate error 106.95 mm | ClimbingCap is the method, AscendMotion the dataset; needs LiDAR and a pre-scanned mesh |
| [Yan et al., ClimbingCap++](http://www.lidarhumanmotion.net/climbingcap-plus/) | 2026, project page | Successor with anatomical skeleton optimisation; ClimbingText: 459k synchronised frames, 398 sequences, 32 climbers, 15 scenes, with motion-language descriptors | Project page only; no venue found |
| [Yan et al., CIMI4D](https://arxiv.org/abs/2303.17948) | 2023, CVPR | 42 sequences, 12 persons, 13 walls, 179,838 frames; IMU, LiDAR and RGB; VIBE PCK@0.5 0.17 pretrained and 0.76 fine-tuned | No finger poses |
| [Elias, Skvarlova, Zezula, SPEED21](https://dl.acm.org/doi/10.1145/3475722.3482795) | 2021, MMSports | 362 runs, 55 climbers, per-frame 2D skeletons of 16 joints | Speed climbing only; estimated, not measured |
| [Akizhanov et al., PACT](https://arxiv.org/abs/2610.00451) | 2026, arXiv:2610.00451 | Pose, contacts and forces from monocular video; ForceWall benchmark: four panels on three-axis force sensors, two climbers, 0/16/32 degrees overhang, 68 clips, 29.6k frames | Preprint |
| [Akizhanov et al., Climber Force and Motion Estimation from Video](https://arxiv.org/abs/2610.00451) | 2025, project page, later PACT | Single camera plus inverse dynamics, validated on a campus board with four force sensors | No error metrics; the project page no longer resolves; the follow-up paper is PACT |
| [Beltran Beltran et al., Climbing Technique Evaluation by Means of Skeleton Video Stream Analysis](https://pmc.ncbi.nlm.nih.gov/articles/PMC10574944/) | 2023, Sensors 23(19):8216 | iPad Pro LiDAR plus Apple Vision 2D skeleton; six novice-error rules; precision above 0.7, recall above 0.75; weight-shift error IoU 0.4 | 21 videos, 3-4 climbers |
| [Qu, Using Pose Estimation to Analyze Rock Climbing Technique](https://cs231n.stanford.edu/2024/papers/using-pose-estimation-to-analyze-rock-climbing-technique.pdf) | 2024, Stanford CS231n report | Rule-based flag and drop-knee detection; F1 0.933 for drop knee, 0.714 for high foot | 40 clips, fixed head-on camera; climber count not specified |
| [Kimura, Tamura et al., Automatic Climbing Move Detection from Fixed-Camera Bouldering Videos](https://ieeexplore.ieee.org/document/11264775) | 2025, IEEE conference | Skeleton-based detection and classification of individual moves such as heel hooks | Paywalled; metadata only |
| [Toepfer, Next step prediction in bouldering](https://dspace.cvut.cz/handle/10467/122524) | 2025, BSc thesis, CTU Prague | Next-move prediction on bouldering footage, following Beta Caller | Full text not retrieved |
| [VideoNet](https://arxiv.org/abs/2605.02834) | 2026, arXiv:2605.02834 | 1,000 actions over 37 domains, including 728 bouldering videos | Bouldering is one class in a general benchmark |
| [PATS: Proficiency-Aware Temporal Sampling](https://arxiv.org/abs/2506.04996) | 2025, arXiv:2506.04996 | Skill assessment on EgoExo4D; reports a 26.22 point accuracy gain on the bouldering subset | EgoExo4D supplies bouldering skill-assessment video |
| [Drolet-Roy et al., Human Pose Estimation in Trampoline Gymnastics](https://arxiv.org/abs/2604.01322) | 2026, arXiv:2604.01322, ECCV MoCha workshop | Fine-tuning ViTPose-S with sports and synthetic data raises 2D AP from 50.5 to 68.4 | Proxy for inverted poses; small test set |

**Not found:** a systematic benchmark of WHAM, TRAM or GVHMR on bouldering
beyond the ClimbingCap comparison; a move classifier for dyno, flag or drop-knee
trained and evaluated on a public labelled dataset (Kimura et al. 2025 report one
but the full text was not read and no dataset is published); any grasp-type
estimator from video.

## 6. Contact, force, biomechanics and perception

This area provides the inputs to a move-cost model: how load moves
between hands and feet as the wall gets steeper, how grip type changes finger
joint angles and maximum load, how body position changes hand load, and how
perception and preview change the sequence a climber chooses. The load cells
and instrumented holds measure force directly and can validate a cost model.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Colombo et al., Design of a sensor network for the quantitative analysis of sport climbing](https://pmc.ncbi.nlm.nih.gov/articles/PMC9986317/) | 2023, Frontiers in Sports and Active Living | 10 custom three-axis load cells, range about 5-1600 N, 80 Hz sampling; validated with 11 climbers | Hardware reference |
| [Pernus Weber et al., Calibration of a novel instrumented mounting screw](https://journals.sagepub.com/doi/10.1177/17543371241306476) | 2025, Proc. IMechE Part P | Low-cost strain-gauge mounting screw measuring force magnitude and direction on holds | Six strain gauges; companion PhD thesis |
| [Kawamura et al., Bolt-Type Force Measurement System for Sport Climbing Holds](https://www.mdpi.com/2076-3417/16/17/8877) | 2026, Applied Sciences 16(17):8877 | Strain-gauge sensors that replace hold bolts | Metadata only |
| [Exel et al., Neuromechanics of finger hangs with arm lock-offs](https://pmc.ncbi.nlm.nih.gov/articles/PMC10623130/) | 2023, Frontiers in Sports and Active Living | OpenSim models, 17 climbers, three elbow angles (90, 135, 180 degrees); shoulder and elbow moments rise with lock-off angle | Finger flexor activity does not follow: the Results give p=0.45 and the Abstract gives p=0.15 |
| [Bonelli et al., Climber's muscle excitation and force distribution at different wall angles and body positions](https://link.springer.com/article/10.1007/s00421-025-06047-y) | 2026, Eur J Appl Physiol 126:2779-2793 (online December 2025) | 14 climbers, surface EMG of 22 muscles; steeper wall shifts load from feet to hands; the DOWN position raises hand load by 23-32% | Static positions, wall angle varied by 5 degrees |
| [Kozma and Pontzer, Determinants of climbing energetic costs in humans](https://journals.biologists.com/jeb/article/224/13/jeb234567/270788) | 2021, J Exp Biol 224(13):jeb234567 | 12 climbers; net cost of transport falls as velocity rises; slope efficiency 24% (95% CI 21-29) | Efficiency comes from a cost-velocity regression, not a whole-task measurement |
| [Ferrer-Uris et al., Exploring forearm muscle coordination across grip positions](https://peerj.com/articles/15464/) | 2023, PeerJ 11:e15464 | 25 climbers; maximal load on a dead hang 133.8 +/- 16.0 kg (sloper), 94.1 +/- 12.4 kg (crimp), 93.6 +/- 11.8 kg (slope), body mass included | Possible EMG crosstalk |
| [van Bergen et al., Reliability and Validity of Functional Grip Strength Measures Across Holds and Body Positions](https://pmc.ncbi.nlm.nih.gov/articles/PMC10503502/) | 2023, Res Q Exerc Sport 94(3):627-637 | 22 climbers; edge strength predicts edge route score (rho 0.579), sloper strength predicts sloper route score (r 0.512), not each other | Online 2022; the outcome measure is route score, not height |
| [Fischer et al., Motion Analysis of the Wrist and Finger Joints in Sport Climbing](https://pmc.ncbi.nlm.nih.gov/articles/PMC11048272/) | 2024, Bioengineering 11(4):370 | 11 elite climbers; mean PIP flexion 87 degrees (crimp), 70 (half crimp), 39 (open hand) | Pulley load inferred, not measured |
| [Luis-del Campo et al., Embodied planning in climbing](https://pmc.ncbi.nlm.nih.gov/articles/PMC10911288/) | 2024, Frontiers in Psychology 15:1337878 | 18 climbers; fixated holds in preview were used twice as often; fixation duration 754.6 ms (used) against 396.8 ms (not used); preview-motor correlation rho 0.796 | Table 1 gives 159 of 244 fixated holds used against 5 of 134 not fixated |
| [Seifert et al., Environmental Design Shapes Perceptual-motor Exploration](https://pmc.ncbi.nlm.nih.gov/articles/PMC4658451/) | 2015, Frontiers in Psychology 6:1819 | n=9; geometric index of entropy falls from 1.33 to 1.08 over four sessions | Specific to the double-edge route |
| [Orth et al., Analysis of Relations between Spatiotemporal Movement Regulation and Performance](https://pmc.ncbi.nlm.nih.gov/articles/PMC5635808/) | 2017, Frontiers in Psychology 8:1744 | Review; 21 of 41 screened studies meet the criteria; hip-trajectory entropy as a traditional measure | Small samples in the primary studies |
| [Seifert et al., Coordination in Climbing](https://pubmed.ncbi.nlm.nih.gov/26604101/) | 2016, Sports Medicine | Review of 42 studies on coordination and expertise | Abstract only |
| [Seifert et al., Route previewing strategies](https://pmc.ncbi.nlm.nih.gov/articles/PMC5404847/) | 2017, PLoS ONE | 18 climbers on one 5b route; four preview profiles from eye tracking | One easy route |
| [Boschker, Bakker, Michaels, Memory for the Functional Characteristics of Climbing Walls](https://doi.org/10.1080/00222890209601928) | 2002, J Motor Behavior | How climbers perceive and remember functional relations between holds | Perception background |
| [Ladha et al., ClimbAX](https://dl.acm.org/doi/10.1145/2493432.2493492) | 2013, ACM UbiComp and ISWC | Accelerometer wearables replicating expert skill assessment | Sensor-based reference |
| [Kosmalla, Daiber, Kruger, ClimbSense](https://dl.acm.org/doi/10.1145/2702123.2702311) | 2015, CHI | Wrist-worn IMUs for automatic climbing route recognition | Sensor-based reference |
| [Beurienne et al., The art of falling](https://pmc.ncbi.nlm.nih.gov/articles/PMC12312403/) | 2025, Frontiers in Sports and Active Living | Fall scenarios associated with bouldering injuries | Abstract only |
| [Epidemiology of Musculoskeletal Injuries Among Climbers](https://pmc.ncbi.nlm.nih.gov/articles/PMC12821603/) | 2025, systematic review | Bouldering and lead time correlate with injury frequency | System review; metadata and summary |
| [Risk factors and injury prevention strategies for overuse injuries in adult climbers](https://pmc.ncbi.nlm.nih.gov/articles/PMC10756908/) | 2023, systematic review | 34 studies; crimp grip, bouldering, higher intensity, lower finger strength and previous injury raise risk | Relevant to injury-risk rules |

**Not found:** a quantified A2 pulley force model; a height-stratified beta study;
climbing-specific differentiable simulation.

## 7. Grade and difficulty estimation

The highest exact accuracy found in this review is 54.18%, with 88.01% within one
grade on the standard MoonBoard split (PointGrade preprint, 2026). For
reference, Duh and Chang asked three climbing experts to grade 40 problems
blindly without climbing them, and reported 45.0% exact and 87.5% within one.
That is a small study with a different protocol, not a controlled comparison
with the 2026 model. Every strong result uses standardised board data with
exact hold coordinates. No peer-reviewed result does grade prediction from real
gym photos; the closest attempt uses 88 hand-labelled Stanford gym photos.

Label quality limits evaluation. Community grades are noisy observations of
difficulty. PointGrade's authors state that the subjective labels create a
ceiling in accuracy.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [O'Mara and Mahmud, Addressing grading bias in rock climbing](https://pmc.ncbi.nlm.nih.gov/articles/PMC11881084/) | 2025, Frontiers in Sports and Active Living 6:1512010 | Survey of 22 studies in route-centric, climber-centric and path-finding groups | Corrigendum exists (10.3389/fspor.2025.1570591); queries closed July 2024 |
| [Stotz et al., PointGrade](https://arxiv.org/abs/2609.17770) | 2026, arXiv:2609.17770 | Scans all 2016 MoonBoard holds in 3D and adds a PointNet++ geometry branch to a sequence model; 54.18% test exact, 88.01% within one | Highest exact accuracy in this review; same splits as Duh and Chang |
| [Duh and Chang, Recurrent Neural Network for MoonBoard Climbing Route Classification and Generation](https://arxiv.org/abs/2102.01788) | 2021, arXiv:2102.01788 | 30,634 problems scraped, 25,096 kept; LSTM on BetaMove sequences: 46.7% exact, 84.7% within one; training accuracy 64.3%; human baseline 45.0% and 87.5% | Ten classes V4-V13; O'Mara and Mahmud (2025) state 13 grades for this paper |
| [Grant et al., Transforming MoonBoard Climbing Route Classification](https://micsymposium.org/mics2023/wp-content/uploads/2023/03/MICS_2023_paper_8788.pdf) | 2023, MICS | Transformer encoder on hold tokens; 48.8% exact, 85.3% within one on MoonBoard 2017 | Transparent split; student work |
| [Petashvili and Rodda, Board-to-Board](https://arxiv.org/abs/2311.12419) | 2023, arXiv:2311.12419 | 2DCNN 42% exact, 84% within one; MAE 0.87, RMSE 1.12; cross-edition best 2.35 MAE | MAE 0.87 on the abstract page and 0.86 in the body text, both for the 2016 single-edition result |
| [Garcia and Rodriguez Cardenas, Learn to Climb by Seeing](https://cs231n.stanford.edu/2024/papers/learn-to-climb-by-seeing-climbing-grade-classification-with-comp.pdf) | 2024, Stanford CS231n report | Rendered board images, 12 classes; best custom CNN 41.87% exact, 73.10% within one; ResNet50, DenseNet121 and ViT are lower | Rendered boards, not photos; the abstract states 40% for the custom CNN |
| [Hlavka and Harianto, Related-Task Self-Supervised Learning for Rock Climbing Route Rating](https://cs231n.stanford.edu/2024/papers/related-task-self-supervised-learning-for-rock-climbing-route-ra.pdf) | 2024, Stanford CS231n report | YOLOv5 on 4,301 hold images, regression head on 88 gym photos; test MSE 1.47 against 4.40 for the sample mean and 4.87 for ResNet from scratch | 18 test routes; student report |
| [Tai, Wu, Hinojosa, Graph Neural Networks in Classifying Rock Climbing Difficulties](https://cs230.stanford.edu/projects_winter_2020/reports/32175834.pdf) | 2020, Stanford CS230 report | Heterogeneous problem-hold graph; 11 classes V4-V14, 13,589 problems; average AUC 0.73 | Student report |
| [psark007, ClimbingBoardGPT](https://github.com/psark007/ClimbingBoardGPT) | 2025-2026, repository | Transformer on 223,112 Kilter plus 33,719 Tension Board 2 routes; 35.8% exact, 79.2% within one, 94.9% within two, R2 0.763 | Not peer reviewed |
| [Sparrow, Guess the Grade](https://zacharysparrow.github.io/projects/guess_the_grade/) | 2025, blog | Tension Board 1 transformer, 1,782 benchmark climbs; just over 30% exact, about 73% within one | Repository hidden at Aurora Climbing's request |
| [Boardsesh climb generator models](https://huggingface.co/fisharmnic/boardsesh-climbgen) | 2026, model card | Grader error 0.99 V (Kilter 12x12), 0.91 V (Kilter Homewall), 1.09 V (MoonBoard 2016); the predicted range contains the real grade for 84-86% of climbs (V0-V7) and 80% (V8-V11) | Self-reported |
| [Heijari, Machine learning-based prediction of Kilter Board climbing routes](https://aaltodoc.aalto.fi/handle/123456789/144736) | 2026, BSc thesis, Aalto University | CNN on Kilter routes: 54% exact, 84% within one; a human comparison gives 47% and 84% | Thesis; batch of 2026 |
| [Enter-tainer, kilter-ml](https://github.com/Enter-tainer/kilter-ml/releases/tag/v1.0.0) | 2026, repository | Vision-only set transformer with masked-hold pretraining; Kilter 1.287 MAE, 40.5% exact, 84.3% within one; also Tension 1, Tension 2 and a decoy board | Licence not checked; reproducible training code |
| [psark007, Kilter-Board-Analysis](https://github.com/psark007/Kilter-Board-Analysis) | 2026, repository | About 140k training climbs, 48 geometry and movement features; 28.4% exact, 68.7% within one | Documents target leakage in an earlier release of that repository |
| [Andric et al., Climbing Route Difficulty Grade Prediction and Explanation](https://dl.acm.org/doi/fullHtml/10.1145/3486622.3493932) | 2021, IEEE/WIC/ACM WI-IAT | Random forest RMSE 0.378 on perceived grade from Vertical-Life indoor data | Predicts perceived grade |
| [Scarff, Estimation of Climbing Route Difficulty using Whole-History Rating](https://arxiv.org/abs/2001.05388) | 2020, arXiv:2001.05388 | 236,095 ascents, 73% successful; 85% accuracy under 10-fold cross-validation | Predicts ascent success, not grade |
| [Drummond and Popinga, Bayesian inference of the climbing grade scale](https://arxiv.org/abs/2111.08140) | 2021 preprint; 2026, J Quantitative Analysis in Sports | 48,679 ascents from theCrag; grades are roughly logarithmic: 2.10x per Ewbank step, 2.09x per French, 2.13x per UIAA, 3.17x per V-grade | Journal version DOI 10.1515/jqas-2026-0040 |
| [Ansel, A Probability-Based Algorithm for Evaluating Climbing Difficulty Grades](https://www.qeios.com/read/UYLI30) | 2023, Qeios | Probabilistic model of boulder and route sections separated by rests | Qeios preprint, peer-approved |
| [Baron, Hau, Weng, Boulder2Vec](https://arxiv.org/abs/2411.02343) | 2024, Carnegie Mellon Sports Analytics Conference | Probabilistic matrix factorization on about 380,000 IFSC result records, 2007-2022 | Predicts competitor performance, not boulder grade |
| [Milanta, Inferring Boulder Grades](https://mmilanta.github.io/boulder-grades/) | 2026, blog | About 1.36M ascent records and 185,000 boulders; Bayesian variational fit with about 82,000 latent parameters; weighted regression of community grade on inferred difficulty gives R2 0.75 | Not confirmed from the page: the share of community grades outside the 95% interval, its ascent-weighted form, and 1.09 V-grades of systematic variance |
| [Ebert et al., Automated Recognition and Difficulty Assessment of Boulder Routes](https://link.springer.com/chapter/10.1007/978-3-319-76213-5_9) | 2018, HealthyIoT, Springer LNICST | Wearable-sensor MLP; 18 climbers, 153 ascents, 13 routes, 3 difficulty groups; 98.04% accuracy on limb features | Small easy task; not a held-out benchmark |
| [UNH, Can Machine Learning Standardize Rock Climbing Route Difficulty?](https://www.unh.edu/news/can-machine-learning-standardize-rock-climbing-route-difficulty) | 2025, press release | Repeats the 84.7% figure | 84.7% is Duh and Chang's within-one result, often misread as exact accuracy |
| [Celik, Model-Based Difficulty Estimation of Indoor Bouldering Routes](https://studenttheses.uu.nl/handle/20.500.12932/475) | 2022, MSc thesis, Utrecht University | Least-cost stance-graph path model with hold types | O'Mara and Mahmud (2025) report a 75% ordering fit over five grades |

**Reading the numbers.** Among the board classifiers listed above, exact
accuracy runs from 28% to 54% and within-one from 68% to 88%. No study is a
benchmark for another: boards, grade granularity, label source and splits
differ. Labels are noisy.

**Not found:** grade prediction on Kilter or Tension in a peer-reviewed
paper; an empirical fit of V, Font, YDS and French conversions beyond the
Bayesian work above; a setter-bias study; grade prediction from real gym
photos at scale.

## 8. Route generation

Generators exist for the MoonBoard, Kilter and Tension boards using LSTM, VAE,
diffusion and transformer methods. Evaluation is weak: one expert rater, no
grade-targeting check, or no metrics at all. One 2026 system measures grade
classification and reports that some generated routes were impossible.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Phillips, Becker, Bradley, Strange Beta](https://arxiv.org/abs/1110.0532) | 2011 preprint; 2012, Chaos 22:013130 | Lorenz-attractor variation of existing routes, a route description notation, Markov smoothing; pilot study and blinded study in a commercial gym | Setter-in-the-loop; no numeric difficulty model |
| [Lo, Embedding and generation of indoor climbing routes with variational autoencoder](https://arxiv.org/abs/2009.13271) | 2020, arXiv:2009.13271 | VAE on 2017 MoonBoard (198 holds, latent dim 16); 22 generated problems uploaded to the app | No metrics |
| [Duh and Chang, DeepRouteSet](https://arxiv.org/abs/2102.01788) | 2021, arXiv:2102.01788 | Grade-conditioned RNN on BetaMove sequences; one expert rated 40 generated problems: 95% reasonable, 80% high quality (recent real problems: 84% and 60%) | One rater; target grade not checked |
| [Stapel, Reidsma, Postma, ClimbGen](https://dl.acm.org/doi/10.1145/3801727.3844922) | 2026, SportsHCI Companion | Affordance-based, climber-personalised route generation for training boards, with grade classification | Authors report some generated routes were impossible |
| [McCormick, BetaZero v2](https://evmojo37.substack.com/p/betazero-v2-a-diffusion-model-for) | 2026, blog | DDPM with convolutional U-Net on 200k+ Tension Board 2 and Kilter climbs downloaded through BoardLib | Qualitative only |
| [McCormick, ml-homewall-climb-generator](https://github.com/EvanMcCormick37/ml-homewall-climb-generator) | repository | Projected diffusion for home walls and system boards | Hobby project |
| [Pa-Sto, kilterboardie](https://github.com/Pa-Sto/kilterboardie) | repository | Conditional VAE, grade-conditioned DDPM and a hierarchical graph transformer on 50-degree Kilter climbs, V3-V13 | One angle only |
| [stfamod, genclimb-large-quantized](https://huggingface.co/stfamod/genclimb-large-quantized) | 2024, model card | Route generator trained on the Kilter board dataset | Model card only |
| [Boardsesh climb generator](https://huggingface.co/fisharmnic/boardsesh-climbgen) | 2026, model card | Small int8 transformer writer plus grader | Self-reported |
| [Rock Climbing Route Generation and Grading as Computational Creativity](https://arxiv.org/abs/2311.02211) | 2023, arXiv:2311.02211 | Position paper framing setting and grading as computational creativity | No experiments |

**Not found:** reinforcement-learning or LLM route generators with reported
results; a standard evaluation for generated routes; a setter-versus-community
bias study.

## 9. Beta planning, motion planning and complexity

Beta planning splits into a discrete problem (which limb moves to which hold,
in what order) and a continuous one (whether the resulting body configuration
is feasible). Robotics research supplies both: stance graphs with linear-program
equilibrium checks, contact planners with sampling-based inner loops, and
contact-implicit trajectory optimisation. The size of a stance graph depends on
the pruning rules that reject infeasible limb configurations, and no published
source reports the size of the pruned graph for a real bouldering problem.

On complexity: no hardness proof specific to climbing was found. The closest
formal result is a proof that discrete footstep reachability for a biped on
flat ground is NP-complete (Perrin, 2011). General motion planning hardness
results (Reif 1979 for PSPACE, Canny and Reif 1987 for 3D shortest paths) are
adjacent, not specific.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Bretl, Motion Planning of Multi-Limbed Robots Subject to Equilibrium Constraints](https://journals.sagepub.com/doi/10.1177/0278364906063979) | 2006, IJRR 25(4):317-342 | Foundational stance-transition and equilibrium formulation for free climbing | Bibliographic record only |
| [Hauser, Bretl, Latombe, Harada, Wilcox, Motion Planning for Legged Robots on Varied Terrain](https://ai.stanford.edu/~latombe/papers/ijrr-08/paper.pdf) | 2008, IJRR 27(11-12):1325-1349 | Stance graph with best-first exploration; equilibrium as a linear program over friction cones and joint torques | A legged-robot paper, not a climbing paper |
| [Or and Rimon, Computation and Graphical Characterization of Robust Multiple-Contact Postures](https://dl.acm.org/doi/abs/10.1177/0278364906072038) | 2006, IJRR 25(11) | Linear-programming test for the stable centre-of-mass region | Usable as a pose-stability check |
| [Tonneau et al., An Efficient Acyclic Contact Planner for Multiped Robots](https://doi.org/10.1109/TRO.2018.2819658) | 2018, IEEE T-RO 34(3):586-601 | Bi-RRT root path, heuristic contact choice, LP equilibrium; under 2 s against 5.42 min for the Hauser method on 20 cm stairs | Not complete; the two times are in different columns of the comparison |
| [Wang et al., NAS: N-step computation of All Solutions to the footstep planning problem](https://arxiv.org/abs/2407.12962) | 2024, arXiv:2407.12962 | Dynamic programming; graph generation complexity O(b^n) | Biped footstep planning |
| [CASSR: Continuous A-Star Search through Reachability](https://arxiv.org/abs/2603.02989) | 2026, ICRA | Contact sequences of up to 30 footsteps in under 125 ms | Footstep planning; asserted exponential growth, not proved |
| [Ferrari et al., Multi-contact planning and control for humanoid robots](https://www.diag.uniroma1.it/~labrob/pub/papers/RAS_23_MultiContact.pdf) | 2023, Robotics and Autonomous Systems 166:104448 | Randomised stance planner; ladder climbing 43.6 s with 39.0 stances; parallel-wall climbing 175.4 s with 44.1 stances | Mean of 100 runs |
| [Derwent, Watson, Adorno, A receding-horizon multi-contact motion planner](https://arxiv.org/abs/2602.11113) | 2026, arXiv:2602.11113 | Posture-generator calls bounded by sum over k of (nR nE)^k | Includes chimney climbing; not holds |
| [Akizhanov et al., Learning Feasible Transitions for Efficient Contact Planning](https://arxiv.org/abs/2407.11788) | 2024, arXiv:2407.11788, PMLR v283 | MCTS with a learned feasibility filter, ROC AUC 0.93 for jumping and 0.95 for trotting; search time cut by over half | Foothold planning, not climbing |
| [Shirai et al., Simultaneous Contact-Rich Grasping and Locomotion](https://arxiv.org/abs/2207.01418) | 2022, IROS | MINLP split by ADMM into MIQP and NLP; two-block ADMM 619 s at 100% success and five-block ADMM 970 s at 90% on a 9.6 kg four-limbed robot on a 45-degree wall | Slow; hardware scale |
| [Newdick et al., Motion Planning for a Climbing Robot with Stochastic Grasps](https://arxiv.org/abs/2209.10687) | 2022, arXiv:2209.10687 | Graph of four-contact stances with probabilistic hold reliability; 95%+ success in simulated 2D caves | Simulation only |
| [Zhang, Lin, Hong, Transition Motion Planning for Multi-Limbed Vertical Climbing Robots](https://arxiv.org/abs/2106.07127) | 2021, arXiv:2106.07127 | Contact switching as a nonlinear program with complementarity constraints | No complexity discussion |
| [Malacarne et al., Bi-Level Optimization for Contact and Motion Planning in Rope-Assisted Legged Robots](https://arxiv.org/abs/2604.26910) | 2026, arXiv:2604.26910 | Cross-entropy outer level, gradient-based NLP inner level; notes exponential growth in candidate contacts | No proof |
| [Lin et al., Optimization Based Motion Planning for Multi-Limbed Vertical Climbing Robots](https://arxiv.org/abs/1909.06339) | 2019, arXiv:1909.06339 | Torso posture by MICP or NLP, then contact forces maximising friction and torque safety factors; hexapod at about 20 cm/min | Chimney-style bracing |
| [Uno et al., LIMBERO](https://arxiv.org/abs/2603.16531) | 2026, arXiv:2603.16531 | Spine-gripper quadruped with a geometry-based graspability map; 0.017 m/s on a steep pumice wall | Conceptually close to a hold-quality score |
| [Perrin, Footstep planning for humanoid robots](https://theses.hal.science/tel-04241437) | 2011, PhD thesis, INPT and LAAS-CNRS | Theorem: reachability for a biped with discrete steps on flat ground is NP-complete | Closest formal hardness result to stance planning |
| [Reif, Complexity of the mover's problem and generalizations](https://doi.org/10.1109/SFCS.1979.10) | 1979, FOCS | PSPACE-hardness of the generalised mover's problem | General result |
| [Canny and Reif, New lower bound techniques for robot motion planning problems](https://doi.org/10.1109/sfcs.1987.42) | 1987, FOCS | NP-hardness of 3D shortest paths | General result |
| [Hartline and Libeskind-Hadas, The Computational Complexity of Motion Planning](https://epubs.siam.org/doi/10.1137/S003614450139517) | 2003, SIAM Review 45(3) | PSPACE-completeness of a Lunar Lockout generalisation; reviews NP and PSPACE results | Tutorial style, not a broad survey |
| [Naderi, Rajamaki, Hamalainen, Discovering and Synthesizing Humanoid Climbing Movements](https://dl.acm.org/doi/10.1145/3072959.3073707) | 2017, ACM TOG 36(4) | Stance graph, k-shortest paths with A* pruning, sampling-based move optimisation, edge costs updated on controller failure | Under a minute per route |
| [Naderi, Babadi, Hamalainen, Learning Physically Based Humanoid Climbing Movements](https://onlinelibrary.wiley.com/doi/abs/10.1111/cgf.13513) | 2018, Computer Graphics Forum 37(8):69-80 | Neural networks predict move success, effort and control | Abstract only |
| [Turedioglu, Model-Based Route Planning and Difficulty Estimation of Indoor Bouldering Problems](https://open.metu.edu.tr/bitstream/handle/11511/102070/10527418.pdf) | 2023, MSc thesis, METU | Dijkstra over nodes of up to four limb positions; Bayesian ordered-logit move cost fitted on 2,456 moves from 201 beta solutions; hand node accuracy 62%, foot 24% | Under-uses feet; the model is the main published cost model |
| [De Barro, Path finding and motion planning in climbing](https://www.um.edu.mt/library/oar/handle/123456789/93395) | 2013, thesis, University of Malta | 2D proof of concept minimising effort | Text not read; an NP-hardness statement attributed to this thesis could not be confirmed |
| [Smith, Investigating Internal Biomechanics for Insights into Climbing Difficulty](https://dspace.mit.edu/handle/1721.1/156560) | 2024, SB thesis, MIT | Static-equilibrium limb forces from pose; arm force rises with listed grade but not significantly | Abstract only |
| [Rai and Kovashka, Generalizing Sports Feedback Generation by Watching Competitions and Reading Books: A Rock Climbing Case Study](https://arxiv.org/abs/2602.08996) | 2026, WACV, pp. 8136-8145 | Video-LLM fine-tuned on climbing competition videos and coaching texts to generate climbing feedback | Uses basketball and soccer as source domains |
| [The Rock Can Talk](https://doi.org/10.1145/3830398.3830582) | 2026, ACM | LLM voice interaction with a climber "digital shadow" | Snippet only; details not confirmed |

**Published cost models** combine move distance (reach, separate for hands and
feet), number of limbs off the wall, and hold difficulty (Turedioglu, 2023;
BetaMove in Duh and Chang, 2021), with a static-equilibrium check for
feasibility (Hauser; Or and Rimon). The equilibrium check covers quasi-static
moves only; a dynamic move can be valid and still fail it. Hold type, hold
orientation and body size are absent from the published cost models listed here.

**Not found:** a climbing-specific hardness proof; peer-reviewed LLM or VLM beta
generation; any source that ties finger load or hold orientation to a per-move
edge cost.

## 10. Physics simulation and simulated climbers

Physics-based climbers exist as research prototypes. One line of work builds a
humanoid that climbs in a simulator (Naderi 2017-2019, Kang 2025); another
builds hardware robots that climb ladders, platforms and walls. No prototype
gives route-level difficulty, and no peer-reviewed dyno feasibility model was
found. The simulation stack is standard: MuJoCo, Drake, Pinocchio, OMPL,
PyBullet, Isaac Sim.

| Work | Year, venue | Result or content | Note |
| --- | --- | --- | --- |
| [Aladdin and Kry, Static Pose Reconstruction with an Instrumented Bouldering Wall](https://www.cs.mcgill.ca/~kry/pubs/vrst12/climbing.pdf) | 2012, VRST | Per-hold force and torque sensors plus motion capture; CMA-ES pose search checked in ODE; regression predicts hip position from hold forces | Static pose, not motion; no difficulty model |
| [Naderi et al., RL for climbing movements](https://research.aalto.fi/files/38172752/SCI_Naderi_A_Reinforcement.2019.pdf) | 2019, IEEE CoG | 44 DoF humanoid, several limbs switch holds at once, reward only | Stance-to-stance reaching; no route-level difficulty |
| [Kang, Gu, Kwon](https://onlinelibrary.wiley.com/doi/full/10.1111/cgf.15284) | 2025, CGF | Hanging policy then climbing policy | Results not given in the abstract |
| [Reda, Ling, van de Panne, Learning to Brachiate via Simplified Model Imitation](https://arxiv.org/abs/2205.03943) | 2022, SIGGRAPH | Point-mass planner gives centre-of-mass path and grab timing, imitated by a 14-link model | Gibbon swinging, not human climbing |
| [Zhao et al., LadderMan](https://arxiv.org/abs/2606.05873) | 2026, arXiv:2606.05873 | Ladder climbing distilled into a depth policy in Isaac Sim; real G1 success 9/10, 6/10, 7/10 on three ladders, about 3.4 s per rung | Inclined ladders up to 75 degrees |
| [Wang et al., APEX](https://arxiv.org/abs/2602.11143) | 2026, arXiv:2602.11143 | Platform climbing on a 29-DoF Unitree G1 in IsaacLab; 15/15 at 0.8 m on hardware, 95.4% over 1,000 simulated trials | Platforms, not holds |
| [Yang et al., Locomotion Beyond Feet](https://arxiv.org/abs/2601.03607) | 2026, arXiv:2601.03607 | 30-DoF ToddlerBot climbs walls and platforms in MuJoCo with RL and zero-shot transfer; a 12 cm wall policy generalises to 9-14 cm | Obstacle climbing, not holds |
| [IMPACT: An Implicit Active-Set Augmented Lagrangian for Fast Contact-Implicit Trajectory Optimization](https://arxiv.org/abs/2605.09127) | 2026, arXiv:2605.09127 | Contact-implicit trajectory optimisation with a C++ implementation | General tool, not climbing |
| [Humanoid Mobility via Attention-based Contacts](https://arxiv.org/abs/2610.31608) | 2026, arXiv:2610.31608 | Attention-based contact controller; Unitree G1 traverses difficult terrain | Contact selection learning |

**Not found:** a ballistic dyno feasibility model; an AnyBody climbing study.

## 11. Datasets

Board data is plentiful and its supply is fragile: the Kilter app changed
hands in March 2026 and the old service was withdrawn. Photo-to-route data is
scarce: the largest public hold instance-segmentation set has 1,509 images, and
The Way Up has the only public per-limb hold-usage annotations, 22 videos on one
wall. Several board datasets below carry explicit hold coordinates or hold
boxes, which gives exact route membership on system boards. Some gym-image
datasets include route labels, but none found here combines holds, a consensus
grade and recorded beta.

| Resource | Type and contents | Licence and status |
| --- | --- | --- |
| [ClimbInst](https://huggingface.co/datasets/ClimbVision/ClimbInst) | Instance segmentation: 1,509 images, 89,020 hold and volume instances, one class, 4.24 GB; masks seeded with SAM 3 then corrected by hand | No licence tag; the card says the licence follows the source images |
| [Roboflow, Climbing Holds and Volumes](https://universe.roboflow.com/blackcreed-xpgxh/climbing-holds-and-volumes) | Hold and volume detection, currently 1,717 images | CC BY 4.0; a 2024 CS231n report cites 4,301 images for this set, so the count depends on export version |
| [tomasslama, Indoor Climbing Gym Hold And Route Segmentation](https://www.kaggle.com/datasets/tomasslama/indoor-climbing-gym-hold-segmentation) | 12.08 GB, 3 image sets from two gyms, model weights; 15, 2 and 2 images per set with polygon labels | CC BY-SA 4.0 |
| [Spaziani, hold classification](https://www.kaggle.com/datasets/diegospaziani/indoor-climbing-gym-hold-classification-dataset) | Real and synthetic hold images, six grip types | CC BY-SA 4.0 |
| [BERNOT-climbing](https://huggingface.co/datasets/samolego/BERNOT-climbing) | 712,909 rows of Moon, Kilter and Tension problems keyed on layout, uuid and angle; hold bounding boxes on setup photos; split by hold-set group | Licence not stated |
| [BB-WILD](https://huggingface.co/datasets/samolego/BB-WILD) | 135,978 BoulderBook problem rows plus 1,425,017 hold bounding boxes | Licence not stated |
| [The Way Up dataset](https://zenodo.org/records/15196867) | 22 annotated videos with hold locations, usage order, time of use, occlusion rates | CC BY 4.0 |
| [AscendMotion (ClimbingCap)](https://arxiv.org/abs/2503.21268) | 412k frames, 22 climbers, 12 walls; RGB, LiDAR and IMU | Licence not checked |
| [CIMI4D](https://arxiv.org/abs/2303.17948) | 42 sequences, 12 persons, 13 walls, 179,838 frames; RGB, LiDAR and IMU | Licence not checked |
| [SPEED21](http://mocap.fi.muni.cz/speed21-dataset) | 362 speed-climbing runs, 55 climbers, 16-joint 2D skeletons | Licence not checked |
| [kilter-climb-real2sim](https://huggingface.co/datasets/knightnemo/kilter-climb-real2sim) | 103 single-climber Kilter clips, 105,164 frames, with climb uuid, angle and grade (14 values); board calibration by homography to the LED grid; SMPL-X motion; lit-hold touch counts from the board; G1 retarget | Videos remain the property of their uploaders; research use only; one board; no per-limb contact labels from vision |
| [stfamod/Kilter-Board-Dataset](https://huggingface.co/datasets/stfamod/Kilter-Board-Dataset) | Source-to-target token sequences for sequence models | MIT per the card; upstream terms unchecked |
| [Vilin97/KilterBoard](https://huggingface.co/datasets/Vilin97/KilterBoard) | SQLite splits, 124 MB, filtered on ascents and grade; 80/10/10 split on uuid | MIT; a third-party project reports 43,871 records after extra filtering, which the card does not state |
| [eastonlee/kilterboard](https://huggingface.co/datasets/eastonlee/kilterboard) | Kilter board image segmentation | Apache-2.0; no dataset card; size not confirmed |
| [gabriead/Kilterboard](https://huggingface.co/datasets/gabriead/Kilterboard) | 178,732 prompt and climb-string pairs | Licence not stated |
| [setrsoft/climbing-holds](https://huggingface.co/datasets/setrsoft/climbing-holds) | About 30 raw 3D hold scans, 279 MB, in construction | CC BY-SA 4.0; the card warns that the shapes stay the property of the manufacturers |
| [OpenBeta/climbing-data](https://github.com/OpenBeta/climbing-data) | JSON Lines routes with name, grade in several scales, type, description, and Mountain Project ratings | CC0; raw data files were temporarily unavailable |
| [eddous/moonboard](https://www.kaggle.com/datasets/eddous/moonboard) | 58,565 boulders in JSON, benchmark skeletons, compressed topo set, grades 6A+ to 8B+ | Reported CC0 |
| [climbio/walls](https://huggingface.co/datasets/climbio/walls) | Wall photos, auto-detected hold outlines, human corrections, routes | CC BY-SA 4.0 |
| [EmptyBlue/RockClimbing-Synth](https://huggingface.co/datasets/EmptyBlue/RockClimbing-Synth) | 175 retargeted climbing trajectories from EmptyBlue, AscendMotion, CIMI4D and Kilter | Licence not confirmed |
| [Bottaro et al., Rocktopo 2024](https://zenodo.org/records/13838949) | UAV photogrammetry and TLS point clouds of an outdoor crag with route polylines | Zenodo record; licence not read |

**Not found:** an explicit-licence Kaggle hold set with peer-reviewed
provenance; a maintained MoonBoard scraper; terms of service for theCrag,
Mountain Project or 8a.nu that allow scraping; public APIs for Stokt or
Vertical-Life.

## 12. Software and libraries

| Project | Role | Licence and status |
| --- | --- | --- |
| [BoardLib](https://github.com/lemeryfertitta/BoardLib) | Downloads public climb databases and logbooks for Aurora-family boards; `pip install boardlib` | MIT, about 178 stars; MoonBoard database unsupported; Kilter database downloads but no longer syncs; new Kilter logbook needs the account email |
| [Climbdex](https://github.com/lemeryfertitta/Climbdex) | Search-by-hold application on BoardLib data; Decoy, Grasshopper, Kilter, Tension, Touchstone | MIT, about 88 stars |
| [Boardsesh](https://github.com/boardsesh/boardsesh) | Web, React Native app and GraphQL backend for board sessions; public and OAuth developer APIs | Code Apache-2.0; hosted service and climb database are not covered |
| [CruxCoach](https://github.com/CruxCoach/CruxCoach) | Offline browsing of 650,000+ climbs across eight boards, Bluetooth LED control, logbook import | GPL-3.0, name and logo reserved |
| [Boardhang](https://github.com/boardhang/boardhang-app) | About 12,000 curated MoonBoard problems, Web Bluetooth LED lighting | MIT |
| [cruxes](https://github.com/tommyjtl/climbing-analysis-toolbox) | Warps video to a reference photo by homography, draws body trajectories, MediaPipe and ViTPose backends | MIT, PyPI version 0.2.1 |
| [Ascend](https://github.com/imix8/ascend) | Colour-quantised hold masks, YOLOv8 pose, centre of mass, hold-use test | MIT, low activity |
| [ClimbingCoach](https://github.com/ZeTioZ/ClimbingCoach) | YOLO pose and hold detection with AR projection | GPL-3.0 |
| [BoulderVision](https://github.com/Basti-codice/BoulderVision) | Browser-only fixed-camera wall application with LED output; also contains a Kilter setup that aligns the camera to known LEDs and recognises the board by blink codes | No licence found |
| [BoulderVision (reiffd7)](https://github.com/reiffd7/BoulderVision) | Python variant: 17-keypoint pose, Roboflow hold detection, velocity and heatmap views | Different project; licence not confirmed |
| [bouldering-beta-app](https://github.com/cweber12/bouldering-beta-app) | Pose skeleton overlaid on a route photo by ORB and homography | No licence found; low activity |
| [NeuralClimb](https://github.com/scsukas8/NeuralClimb) | Hold detection and classification by colour | No licence file; video processing was never implemented |
| [DeepClimb](https://github.com/ColasGael/DeepClimb) | 2019 CS231n MoonBoard classifier with a scraper and report | No licence file |
| [ClimbingCoM](https://github.com/ahward21/ClimbingCoM) | 3D pose, centre-of-mass tracking, ML hold segmentation, OpenSim export | MIT |
| [ClimbingMuse](https://github.com/tedbergstrand/ClimbingMuse) | Pose estimation and movement analysis | Apache-2.0 for non-commercial use; commercial licence on request |
| [Ascension](https://github.com/Ascension-EIP/Ascension) | Flutter app, Go API gateway and Python workers; MediaPipe pose, LLM coaching | Licence not confirmed |
| [kilter-ml](https://github.com/Enter-tainer/kilter-ml) | Vision-only set transformer with masked-hold pretraining across multiple boards | Reproducible training code |
| [wall-scanner](https://github.com/monkut/wall-scanner) | Android ARCore handheld wall scanner: point cloud, wall plane, hold detection, route grouping | Licence not confirmed |
| [climbing-beta](https://github.com/1SS28/climbing-beta) | Hold detection plus unsupervised CIELAB colour clustering for route membership and a beta search | AGPL-3.0 |
| [LZRvision](https://lzr.vision/) | Commercial system that identifies holds and projects route highlights on system boards | Commercial; integrates with CRUX, Boardsesh and BoulderBook |

General libraries: OpenCV, Kornia, COLMAP, ORB-SLAM3, Open3D, GTSAM,
AliceVision/Meshroom, MMPose, Ultralytics, PyTorch Geometric, OMPL, MuJoCo,
Pinocchio, Drake, CasADi.

## 13. Licensing and data access

The legal position constrains what board data can be used commercially. It
changed in March 2026.
- **Ultralytics YOLO** is dual-licensed: AGPL-3.0 or a paid enterprise
  licence. This covers v5, v8, YOLO11 and YOLO26, including models trained
  on that code. Current generation is YOLO26.
  ([licence page](https://www.ultralytics.com/license))
- **SAM 3** ships under a custom SAM License, dated 19 November 2025, that
  permits research and commercial use with restrictions on reverse
  engineering and redistribution.
  ([LICENSE](https://github.com/facebookresearch/sam3/blob/main/LICENSE))
- **Kilter and Aurora, March 2026.** Kilter, LLC sent Aurora Climbing a
  cease-and-desist letter on 19 March 2026 covering the Kilter trademark and
  copyrights, including name, logo and board layout images. Aurora removed the
  old Kilter application from the app stores on 26 March 2026 and stopped the
  Kilter service. Kilter released a new application within hours of the removal;
  a press release followed on 31 March 2026. Aurora itself continues for Tension,
  Decoy, Grasshopper and Touchstone. Court record: Aurora Climbing Inc. v Kilter,
  LLC, 2026 BCSC 290. ([Climbing](https://www.climbing.com/news/why-the-kilter-board-app-suddenly-disappeared/),
  [Climbing Business Journal](https://climbingbusinessjournal.com/new-kilter-board-app-reclaim-the-boulders-you-created/))
- **Consequences for data.** The new Kilter API has no benchmark or mirror
  fields; the old climb database still downloads (climbs up to January 2026,
  same identifiers) but cannot be synchronised; image download is broken.
  Tension and the other Aurora boards still work through BoardLib ([BoardLib](https://github.com/lemeryfertitta/BoardLib)).
- **Aurora terms of use** (last updated 27 February 2023) forbid automated
  access that sends more requests than a human could, bypassing access
  restrictions, building a competitive product, harvesting data about
  individuals, and creating derivative works of Aurora IP. Contributed
  content is licensed to Aurora on a perpetual, irrevocable basis. Use is
  personal and non-commercial.
  ([terms](https://auroraboardapp.com/terms-of-use))
- **Kilter, LLC terms** (last updated 9 March 2026) state explicitly: do not
  "extensively or automatically copy any content from the Services (in other
  words, no scraping)". Personal non-commercial use only.
  ([terms](https://kilterboard.io/terms))
- **MoonBoard** has no public API and no data export. Problem pages are behind
a security challenge, the official app uses device attestation that the cited
community tools do not bypass, and the June 2026 app migration retired the
previous API.
  Community tools proxy a real phone session.
  ([BoardLib](https://github.com/lemeryfertitta/BoardLib),
  [scraper notes](https://github.com/mbdalpha/moonboard-scraper))
- **theCrag** has an API that requires a signed legal agreement, and its terms
  forbid scraping. Since 17 August 2026 it offers free personal API keys for
  read access to a climber's own logbook.
  ([API](https://www.thecrag.com/en/article/api),
  [terms](https://www.thecrag.com/en/terms))
- **Mountain Project** has no API. Adventure Projects deprecated the public
  data API in 2020 and onX declines new requests.
  ([data page](https://www.mountainproject.com/data))
- **8a.nu** has no public API; the official route is a CSV logbook export.
  Vertical-Life runs 8a.nu and publishes no API.
  ([forum answer](https://www.8a.nu/forum/general/thread/8a-nu-api),
  [export instructions](https://www.thecrag.com/en/article/export8a))
- **TopLogger** has an undocumented API at `api.toplogger.nu/v1`, documented
  by third parties. ([community docs](https://github.com/rubenvanerk/toplogger-api-docs))
- **Stokt** has no public API found.

**Practical reading:** the cited Aurora and Kilter terms restrict use to personal,
non-commercial purposes. Collection dates and upstream permissions were not
established for the datasets listed in section 11; several carry no licence tag.

## 14. Books and practitioner material

| Work | Year | Relevance |
| --- | --- | --- |
| Seifert, Wolf, Schweizer (eds.), The Science of Climbing and Mountaineering | 2016, Routledge | Physiology, biomechanics, motor control, psychology, equipment |
| Seifert, Wolf, Reed, Langer (eds.), The Science of Climbing, 2nd edition | Routledge, copyright 2027, listing December 2026 | Adds technology, AI and performance-analysis chapters; not released |
| Anderson, Fundamentals of Routesetting | 2014, Wolverine Publishing | Gym setting for tall and short climbers, tempo, technique variety, injury risk |
| De Smit and Bell, I Routesetter | 2024, Kilter Grips and Atari Climbing | Setter handbook covering holds, styles and grading |
| Horst, Training for Climbing | Simon and Schuster | Mainstream training reference; edition year not confirmed |

## 15. Open gaps

1. **Paired data is scarce.** One Kilter set pairs 103 climber clips with
   grades and board-calibrated hold-touch counts. No public set found here pairs
   gym-wall images with holds, a consensus grade and recorded beta.
2. **Hold semantics.** No benchmark found here for hold type, size or
   orientation from images.
3. **Beta extraction.** Hold usage reaches about 90% event F1 only with given
   hold boxes on one wall; hand occlusion is one reported failure mode.
4. **Grading.** Exact accuracy runs from 28% to 54% on standardised boards.
   Label quality limits evaluation. No gym-photo result at scale.
5. **Move cost.** The best cost models use reach, limbs off the wall and hold
   difficulty; Turedioglu's 2023 model reports foot accuracy of about 24%.
   Hold orientation and body size are not tied to per-move costs.
6. **Complexity.** No climbing-specific hardness proof. No source reports the
   size of the pruned stance graph or evaluates whether beam search or Dijkstra
   is practical for a real bouldering problem.
7. **Evaluation.** No standard found here for generated routes; there is no
   peer-reviewed beta generation to evaluate.
8. **Data access.** Aurora and Kilter data is restricted by terms and by the
   March 2026 change; theCrag terms forbid scraping.

Each item is what this review found missing, not a proof that it does not exist.

