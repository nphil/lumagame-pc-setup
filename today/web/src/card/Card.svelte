<script lang="ts">
  // The GeForce RTX 3080 Founders Edition, traced from the maker's photo. It is as alive as the real
  // one: the fan turns at its speed and stands at 0, the metal warms with the chip.
  let { name, celsius, fan }: { name: string; celsius: number | null; fan: number | null } = $props();

  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  const warm = $derived(celsius == null ? 0 : clamp((celsius - 35) / 40));
  const hot = $derived(celsius == null ? 0 : clamp((celsius - 70) / 20));
  const label = $derived(
    [name, celsius == null ? null : `${Math.round(celsius)} degrees`, fan ? 'fan turning' : 'fan still'].filter(Boolean).join(', '),
  );

  let rotor: HTMLDivElement;
  let spin: Animation | null = null;
  $effect(() => {
    const speed = matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : (fan ?? 0) / 100;
    if (speed <= 0) return void spin?.pause();
    spin ??= rotor.animate([{ transform: 'rotate(0turn)' }, { transform: 'rotate(1turn)' }], { duration: 600, iterations: Infinity });
    spin.updatePlaybackRate(speed);
    spin.play();
  });

  const OUTER =
    'M81 162Q81 154 89 154H500Q544 154 560 170L752 362Q774 384 798 384H840Q856 384 866 376L1072 170Q1095 154 1125 154H1465Q1540 154 1540 230V580Q1540 656 1465 656H1125Q1095 656 1075 635L876 434Q862 420 840 420H775Q755 420 735 430L560 605Q520 655 480 655H155Q81 655 81 590Z';
  const PLATE = 'M115 235Q115 185 165 185H515Q540 185 557 202L715 360Q736 390 715 420L535 600Q510 625 485 625H165Q115 625 115 575Z';
  const BAY = 'M915 375L1090 200Q1108 183 1140 183H1465Q1513 185 1513 235V580Q1513 628 1465 628H1140Q1112 628 1092 608L915 433Q896 404 915 375Z';
  const BLADES = [0, 40, 80, 120, 160, 200, 240, 280, 320];
</script>

<div class="card" role="img" aria-label={label}>
  <div class="glow warm" style:opacity={warm}></div>
  <div class="glow hot" style:opacity={hot}></div>

  <svg class="body" viewBox="0 0 1568 680" aria-hidden="true">
    <defs>
      <linearGradient id="silver" x1="0" y1="0" x2="0.18" y2="1">
        <stop offset="0" class="s1" />
        <stop offset="0.3" class="s2" />
        <stop offset="0.62" class="s3" />
        <stop offset="1" class="s4" />
      </linearGradient>
      <linearGradient id="plate" x1="0" y1="0" x2="0.35" y2="1">
        <stop offset="0" class="p1" />
        <stop offset="0.45" class="p2" />
        <stop offset="1" class="p3" />
      </linearGradient>
      <linearGradient id="top-plate" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="t1" />
        <stop offset="1" class="p2" />
      </linearGradient>
      <pattern id="fin-up" width="14" height="14" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
        <rect class="fin" width="3.4" height="14" />
      </pattern>
      <pattern id="fin-down" width="14" height="14" patternUnits="userSpaceOnUse" patternTransform="rotate(-45)">
        <rect class="fin" width="3.4" height="14" />
      </pattern>
      <clipPath id="bay"><path d={BAY} /></clipPath>
    </defs>

    <!-- slot connector -->
    <path class="board" d="M316 112H746V136H760V150H797L790 158H316Z" />
    <path class="trace" d="M332 128H362M396 124H520L534 138H610M548 122H660M672 136H730M400 146H470M620 146H700" />
    <path class="pins" d="M320 105H371M386 105H744" />
    <path class="metal" d="M760 105H825V129L796 150H760Z" />

    <!-- mounting bracket -->
    <path class="metal" d="M77 57L78 16H85L86 57H89V620H77ZM89 70L103 58V29H108V80L97 92H89Z" />
    <path class="metal" d="M14 620H34V631H14ZM40 615H54V628H40ZM56 626L77 610H94V620Z" />

    <path class="top-plate" d="M557 155H793V170Q793 177 801 177H888Q896 177 896 169V155H1065L850 379Q846 385 838 385H778Q771 385 766 379Z" />
    <path class="under" d="M778 420H848L1063 645Q1068 654 1055 654H572Q560 654 566 645Z" />

    <path class="bay" d={BAY} />
    <g clip-path="url(#bay)">
      <rect x="890" y="183" width="625" height="222" fill="url(#fin-up)" />
      <rect x="890" y="405" width="625" height="224" fill="url(#fin-down)" />
    </g>

    <path class="plate" d={PLATE} />

    <path class="silver" fill-rule="evenodd" d="{OUTER}{PLATE}{BAY}" />
    <path class="tint warm" style:opacity={warm * 0.55} fill-rule="evenodd" d="{OUTER}{PLATE}{BAY}" />
    <path class="tint hot" style:opacity={hot * 0.6} fill-rule="evenodd" d="{OUTER}{PLATE}{BAY}" />
    <path class="shine" d={OUTER} />
    <path class="lip" d="{PLATE}{BAY}" />
    <path class="seam" d="{PLATE}{BAY}" />
    <path class="joint" d="M157 155L181 183M157 654L181 627M1482 156L1470 183M775 385V420M841 385V420" />
    <path class="screw" d="M159 185a7 7 0 0 0 14 0ZM462 185a7 7 0 0 0 14 0ZM159 625a7 7 0 0 1 14 0ZM462 625a7 7 0 0 1 14 0Z" />

    <!-- RTX 3080 -->
    <path
      class="letters"
      d="M262 423V390.5H280Q284.5 390.5 284.5 395V401Q284.5 405.5 280 405.5H262M274 405.5L285 423M291 390.5H320M305.5 390.5V423M326 387.5L350 423M350 387.5L326 423M366 390.5H383Q388 390.5 388 395V401Q388 405 383 405H373M383 405Q388 405 388 409V415Q388 419.5 383 419.5H366M404 390.5H414Q419 390.5 419 395.5V414.5Q419 419.5 414 419.5H404Q399.5 419.5 399.5 414.5V395.5Q399.5 390.5 404 390.5ZM437 390.5H447Q451 390.5 451 394.5V401Q451 405 447 405H437Q433 405 433 401V394.5Q433 390.5 437 390.5ZM437 405H447Q452 405 452 409.5V415Q452 419.5 447 419.5H437Q432 419.5 432 415V409.5Q432 405 437 405ZM469 390.5H479Q484 390.5 484 395.5V414.5Q484 419.5 479 419.5H469Q464.5 419.5 464.5 414.5V395.5Q464.5 390.5 469 390.5Z"
    />
    <text class="maker" x="584" y="578" transform="rotate(-45 584 574)">NVIDIA</text>
  </svg>

  <div class="rotor" bind:this={rotor}>
    <svg viewBox="-224 -224 448 448" aria-hidden="true">
      <defs>
        <linearGradient id="blade" gradientUnits="userSpaceOnUse" x1="150" y1="0" x2="110" y2="-90">
          <stop offset="0" class="b1" />
          <stop offset="1" class="b2" />
        </linearGradient>
        <radialGradient id="hub">
          <stop offset="0" class="h1" />
          <stop offset="1" class="h2" />
        </radialGradient>
      </defs>
      <circle class="well" r="216" />
      {#each BLADES as turn (turn)}
        <g transform="rotate({turn})">
          <path class="blade" d="M84 -2Q142 -24 212 5A212 212 0 0 0 182 -108Q108 -96 70 -46A84 84 0 0 1 84 -2Z" />
          <path class="rim" d="M82 -2Q142 -24 212 5" />
        </g>
      {/each}
      <circle class="ring" r="217" />
      <circle class="boss" r="84" />
      <circle class="hub" r="76" />
      <circle class="groove" r="62" />
      <circle class="groove" r="47" />
      <circle class="groove" r="32" />
      <circle class="groove" r="17" />
      <path class="gleam" d="M0 0L-49 -58A76 76 0 0 1 -20 -73ZM0 0L49 58A76 76 0 0 1 20 73Z" />
    </svg>
  </div>
</div>

<style>
  .card {
    position: relative;
    width: 100%;
    aspect-ratio: 1568 / 680;
    isolation: isolate;
  }

  .body {
    display: block;
    width: 100%;
    filter: drop-shadow(var(--lu-shadow-card));
  }

  .rotor {
    position: absolute;
    left: 65.05%;
    top: 26.62%;
    width: 28.57%;
    height: 65.88%;
    will-change: transform;
  }

  .rotor svg {
    display: block;
    width: 100%;
    height: 100%;
  }

  .glow {
    position: absolute;
    inset: 4% 0 -12%;
    z-index: -1;
    pointer-events: none;
    background: radial-gradient(closest-side, color-mix(in srgb, var(--card-warm) 30%, transparent), transparent);
    transition: opacity var(--lu-motion-layer) linear;
  }

  .glow.hot {
    background: radial-gradient(closest-side, color-mix(in srgb, var(--card-hot) 34%, transparent), transparent);
  }

  .s1 {
    stop-color: var(--card-silver-1);
  }
  .s2 {
    stop-color: var(--card-silver-2);
  }
  .s3 {
    stop-color: var(--card-silver-3);
  }
  .s4 {
    stop-color: var(--card-silver-4);
  }
  .p1 {
    stop-color: var(--card-plate-1);
  }
  .p2 {
    stop-color: var(--card-plate-2);
  }
  .p3 {
    stop-color: var(--card-plate-3);
  }
  .t1 {
    stop-color: var(--card-top-plate);
  }
  .b1 {
    stop-color: var(--card-blade-1);
  }
  .b2 {
    stop-color: var(--card-blade-2);
  }
  .h1 {
    stop-color: var(--card-hub-1);
  }
  .h2 {
    stop-color: var(--card-hub-2);
  }

  .silver {
    fill: url(#silver);
  }
  .tint {
    mix-blend-mode: multiply;
    transition: opacity var(--lu-motion-layer) linear;
  }
  .tint.warm {
    fill: var(--card-warm);
  }
  .tint.hot {
    fill: var(--card-hot);
  }
  .shine {
    fill: none;
    stroke: var(--card-silver-1);
    stroke-width: 2.5;
    opacity: 0.6;
  }
  .lip {
    fill: none;
    stroke: var(--card-silver-1);
    stroke-width: 11;
    opacity: 0.45;
  }
  .seam {
    fill: none;
    stroke: var(--card-gap);
    stroke-width: 6;
  }
  .joint {
    fill: none;
    stroke: var(--card-gap);
    stroke-width: 2;
    opacity: 0.6;
  }
  .screw {
    fill: var(--card-gap);
  }
  .plate {
    fill: url(#plate);
  }
  .top-plate {
    fill: url(#top-plate);
    stroke: var(--card-silver-3);
    stroke-width: 3;
  }
  .under {
    fill: var(--card-plate-2);
    stroke: var(--card-silver-3);
    stroke-width: 3;
  }
  .gleam {
    fill: var(--card-silver-1);
    opacity: 0.1;
  }
  .bay {
    fill: var(--card-bay);
  }
  .fin {
    fill: var(--card-fin);
    opacity: 0.55;
  }
  .board {
    fill: var(--card-board);
  }
  .trace {
    fill: none;
    stroke: var(--card-metal);
    stroke-width: 2.5;
    opacity: 0.55;
  }
  .pins {
    fill: none;
    stroke: var(--card-gold);
    stroke-width: 22;
    stroke-dasharray: 4.2 1.9;
  }
  .metal {
    fill: var(--card-metal);
  }
  .letters {
    fill: none;
    stroke: var(--card-letters);
    stroke-width: 6.8;
  }
  .maker {
    fill: var(--card-gap);
    font-size: 15px;
    font-weight: 800;
    text-anchor: middle;
  }

  .well {
    fill: var(--card-bay);
    opacity: 0.55;
  }
  .blade {
    fill: url(#blade);
  }
  .rim {
    fill: none;
    stroke: var(--card-rim);
    stroke-width: 2.6;
    stroke-linecap: round;
    opacity: 0.55;
  }
  .ring {
    fill: none;
    stroke: var(--card-plate-2);
    stroke-width: 9;
  }
  .boss {
    fill: var(--card-gap);
  }
  .hub {
    fill: url(#hub);
  }
  .groove {
    fill: none;
    stroke: var(--card-rim);
    stroke-width: 1.5;
    opacity: 0.14;
  }
</style>
