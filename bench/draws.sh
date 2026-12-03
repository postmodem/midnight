# Measures what a frame of shapes, text or images costs the device. Runs
# inside the compositor of the window tests:
#
#   nix develop -c bash tests/window/compositor.sh bash bench/draws.sh
#
# bench/draw_frame.12am runs with 0, 10,000, 100,000 and 1,000,000 shapes,
# drawn by its GPU render system and, as a second program, by the same
# system made ordinary, whose list is sent to the device every frame. Then
# bench/draw_text.12am runs with 0, 10,000 and 100,000 characters of
# text, in lines of 40 at 24 points, drawn by an ordinary system. Then
# bench/draw_image.12am runs with 0, 10,000, 100,000 and 1,000,000 opaque
# images of 16 by 16 pixels, and 10,000 over a 1920 by 1080 image that
# fills the window, drawn by its GPU system and by an ordinary one. Then
# bench/draw_rotate.12am runs with 10,000, 100,000 and 1,000,000 upright and
# rotated 16 by 16 rectangles and images, drawn by its GPU system and by an
# ordinary one. Then bench/draw_lines.12am runs with 10,000 lines of 400
# pixels at 45 degrees, 12 pixels wide, drawn by an ordinary system. Then
# bench/draw_paint.12am runs with 10,000 and 100,000 turned ellipses,
# tapered lines, and rectangles painted with Gradient.down and with
# Gradient.out, 10,000 tapered lines painted with Gradient.out (two records
# each), and 1,000,000 circles painted with Gradient.out, drawn by its GPU
# system and by an ordinary one. Then bench/draw_light.12am runs with 1,000
# circles laid over and as light, under Filter::Crisp and Filter::Smooth,
# and with one rectangle that fills the frame, laid over and as light. Each
# runs RUNS times (default 3) with its window shown and headless, and the
# fastest run of each counts. A headless window makes no frame and runs
# no render system, so "frame" is shown minus headless: the time a frame
# of those draws adds to a tick, the render systems making its list and
# the device drawing it. The device is the one the Vulkan loader finds, which a
# VK_DRIVER_FILES the caller sets chooses; for Mesa's llvmpipe, set
# MIDNIGHT_GPU=software and RENDERER=pixman too, so that the programs may
# use it and the compositor draws on the CPU. MIDNIGHT
# is the compiler (default: cargo run from the repository).

set -euo pipefail
runs=${RUNS:-3}
here=$(cd "$(dirname "$0")/.." && pwd)
if [ -n "${MIDNIGHT:-}" ]; then
  read -r -a midnight <<< "$MIDNIGHT"
else
  midnight=(cargo run -q --release --manifest-path "$here/Cargo.toml" --)
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The fastest ms_per_tick of RUNS runs of program $1, with MIDNIGHT_WINDOW
# set to $2 (empty: a window as the desktop gives).
best() {
  local fastest="" ms
  for _ in $(seq "$runs"); do
    if [ -n "$2" ]; then
      ms=$(MIDNIGHT_WINDOW="$2" "$1" | awk -F': ' '$1 == "ms_per_tick" { print $2 }')
    else
      ms=$("$1" | awk -F': ' '$1 == "ms_per_tick" { print $2 }')
    fi
    if [ -z "$fastest" ] || awk -v a="$ms" -v b="$fastest" 'BEGIN { exit !(a < b) }'; then
      fastest=$ms
    fi
  done
  echo "$fastest"
}

device=""
printf '%-10s %-11s %12s %12s %12s\n' shapes "drawn by" shown headless frame
for shapes in 0 10000 100000 1000000; do
  for side in gpu cpu; do
    name="draw_${side}_$shapes"
    if [ "$side" = gpu ]; then
      sed "s/^SHAPES = .*/SHAPES = $shapes/" "$here/bench/draw_frame.12am" > "$work/$name.12am"
    else
      sed -e "s/^SHAPES = .*/SHAPES = $shapes/" -e 's/^gpu render system show/render system show/' \
        "$here/bench/draw_frame.12am" > "$work/$name.12am"
    fi
    "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
    if [ -z "$device" ]; then
      device=$(MIDNIGHT_GPU=${MIDNIGHT_GPU:+$MIDNIGHT_GPU,}info MIDNIGHT_WINDOW=headless "$work/$name" 2>&1 >/dev/null |
        sed -n '1s/^midnight: gpu: //p')
    fi
    shown=$(best "$work/$name" "")
    headless=$(best "$work/$name" headless)
    frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
    printf '%-10s %-11s %9s ms %9s ms %9s ms\n' "$shapes" "$side" "$shown" "$headless" "$frame"
  done
done
printf '\n%-10s %-11s %12s %12s %12s\n' characters "drawn by" shown headless frame
for characters in 0 10000 100000; do
  name="draw_text_$characters"
  sed "s/^CHARACTERS = .*/CHARACTERS = $characters/" "$here/bench/draw_text.12am" > "$work/$name.12am"
  "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
  shown=$(best "$work/$name" "")
  headless=$(best "$work/$name" headless)
  frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
  printf '%-10s %-11s %9s ms %9s ms %9s ms\n' "$characters" cpu "$shown" "$headless" "$frame"
done
cp -r "$here/bench/art" "$work/art"
printf '\n%-14s %-11s %12s %12s %12s\n' images "drawn by" shown headless frame
for spec in 0:false 10000:false 100000:false 1000000:false 10000:true; do
  images=${spec%:*}
  backdrop=${spec#*:}
  label=$images
  if [ "$backdrop" = true ]; then
    label="${images}+bg"
  fi
  for side in gpu cpu; do
    name="draw_image_${side}_${images}_${backdrop}"
    if [ "$side" = gpu ]; then
      sed -e "s/^IMAGES = .*/IMAGES = $images/" -e "s/^BACKDROP = .*/BACKDROP = $backdrop/" \
        "$here/bench/draw_image.12am" > "$work/$name.12am"
    else
      sed -e "s/^IMAGES = .*/IMAGES = $images/" -e "s/^BACKDROP = .*/BACKDROP = $backdrop/" \
        -e 's/^gpu render system show/render system show/' \
        "$here/bench/draw_image.12am" > "$work/$name.12am"
    fi
    "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
    shown=$(best "$work/$name" "")
    headless=$(best "$work/$name" headless)
    frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
    printf '%-14s %-11s %9s ms %9s ms %9s ms\n' "$label" "$side" "$shown" "$headless" "$frame"
  done
done
printf '\n%-18s %-11s %12s %12s %12s\n' rotated "drawn by" shown headless frame
for spec in \
  10000:false:false 10000:false:true \
  100000:false:false 100000:false:true \
  1000000:false:false 1000000:false:true \
  10000:true:false 10000:true:true \
  100000:true:false 100000:true:true \
  1000000:true:false 1000000:true:true; do
  IFS=: read -r count imgs rot <<< "$spec"
  kind="rect"
  if [ "$imgs" = true ]; then
    kind="image"
  fi
  orient="upright"
  if [ "$rot" = true ]; then
    orient="rot"
  fi
  label="${count}:${kind}:${orient}"
  for side in gpu cpu; do
    name="draw_rot_${side}_${count}_${kind}_${orient}"
    if [ "$side" = gpu ]; then
      sed -e "s/^DRAWS = .*/DRAWS = $count/" -e "s/^IMAGES = .*/IMAGES = $imgs/" \
        -e "s/^ROTATED = .*/ROTATED = $rot/" \
        "$here/bench/draw_rotate.12am" > "$work/$name.12am"
    else
      sed -e "s/^DRAWS = .*/DRAWS = $count/" -e "s/^IMAGES = .*/IMAGES = $imgs/" \
        -e "s/^ROTATED = .*/ROTATED = $rot/" -e 's/^gpu render system show/render system show/' \
        "$here/bench/draw_rotate.12am" > "$work/$name.12am"
    fi
    "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
    shown=$(best "$work/$name" "")
    headless=$(best "$work/$name" headless)
    frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
    printf '%-18s %-11s %9s ms %9s ms %9s ms\n' "$label" "$side" "$shown" "$headless" "$frame"
  done
done
printf '\n%-18s %-11s %12s %12s %12s\n' "lines at 45" "drawn by" shown headless frame
for lines in 10000; do
  name="draw_lines_$lines"
  sed "s/^LINES = .*/LINES = $lines/" "$here/bench/draw_lines.12am" > "$work/$name.12am"
  "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
  shown=$(best "$work/$name" "")
  headless=$(best "$work/$name" headless)
  frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
  printf '%-18s %-11s %9s ms %9s ms %9s ms\n' "$lines" cpu "$shown" "$headless" "$frame"
done
printf '\n%-20s %-11s %12s %12s %12s\n' "paint (16 by 16)" "drawn by" shown headless frame
for spec in \
  10000:ellipse:cpu 100000:ellipse:cpu \
  10000:taper:cpu 100000:taper:cpu \
  10000:rect-down:cpu 100000:rect-down:cpu \
  10000:rect-out:cpu 100000:rect-out:cpu \
  10000:taper-out:cpu \
  1000000:circle-out:gpu 1000000:circle-out:cpu; do
  IFS=: read -r count kind side <<< "$spec"
  case "$kind" in
    ellipse) draw='Draw.ellipse(s.x + 8, s.y + 8, 8, 5, s.tint, angle: s.angle)' ;;
    taper) draw='Draw.line(s.x, s.y, s.x + 16, s.y + 16, 4, s.tint, end_width: 1)' ;;
    rect-down) draw='Draw.rect(s.x, s.y, 16, 16, Gradient.down(s.tint, EDGE))' ;;
    rect-out) draw='Draw.rect(s.x, s.y, 16, 16, Gradient.out(s.tint, EDGE))' ;;
    taper-out) draw='Draw.line(s.x, s.y, s.x + 16, s.y + 16, 4, Gradient.out(s.tint, EDGE), end_width: 1)' ;;
    circle-out) draw='Draw.circle(s.x + 8, s.y + 8, 8, Gradient.out(s.tint, EDGE))' ;;
  esac
  name="draw_paint_${side}_${count}_${kind}"
  header='render system show'
  if [ "$side" = gpu ]; then
    header='gpu render system show'
  fi
  sed -e "s/^SHAPES = .*/SHAPES = $count/" -e "s/^render system show/$header/" \
    -e "s/^    Draw\..*/    $draw/" "$here/bench/draw_paint.12am" > "$work/$name.12am"
  "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
  shown=$(best "$work/$name" "")
  headless=$(best "$work/$name" headless)
  frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
  printf '%-20s %-11s %9s ms %9s ms %9s ms\n' "$count:$kind" "$side" "$shown" "$headless" "$frame"
done
printf '\n%-20s %-11s %12s %12s %12s\n' light "drawn by" shown headless frame
for spec in \
  1000:over:Crisp 1000:add:Crisp \
  1000:over:Smooth 1000:add:Smooth \
  full:over:Crisp full:add:Crisp; do
  IFS=: read -r count blend filter <<< "$spec"
  full=false
  lights=$count
  if [ "$count" = full ]; then
    full=true
    lights=0
  fi
  mode=Add
  if [ "$blend" = over ]; then
    mode=Over
  fi
  name="draw_light_${count}_${blend}_${filter}"
  sed -e "s/^LIGHTS = .*/LIGHTS = $lights/" -e "s/^FULL = .*/FULL = $full/" \
    -e "s/filter: Filter::Crisp, blend: Blend::Add/filter: Filter::$filter, blend: Blend::$mode/" \
    "$here/bench/draw_light.12am" > "$work/$name.12am"
  "${midnight[@]}" build "$work/$name.12am" -o "$work/$name"
  shown=$(best "$work/$name" "")
  headless=$(best "$work/$name" headless)
  frame=$(awk -v a="$shown" -v b="$headless" 'BEGIN { printf "%.3f", a - b }')
  printf '%-20s %-11s %9s ms %9s ms %9s ms\n' "$count:$blend:$filter" cpu "$shown" "$headless" "$frame"
done
echo "device: $device"
