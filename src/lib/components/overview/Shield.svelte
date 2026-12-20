<script lang="ts">
  import { cyberFxEnabled } from '$stores/ui';
  let { busy = false }: { busy?: boolean } = $props();
</script>

<svg class:still={!$cyberFxEnabled} class:busy aria-hidden="true" viewBox="0 0 500 240" fill="none">
  <defs>
    <linearGradient id="shield-rim" x1="0" x2="1" y1=".25" y2=".75">
      <stop stop-color="#1fb6e8"/><stop offset=".13" stop-color="#90ffff"/>
      <stop offset=".4" stop-color="#37d8fe"/><stop offset=".57" stop-color="#5276ff"/>
      <stop offset=".8" stop-color="#a47cff"/><stop offset="1" stop-color="#f95bf5"/>
    </linearGradient>
    <linearGradient id="shield-cut" x2=".7" y2="1">
      <stop stop-color="#4efbff"/><stop offset=".25" stop-color="#0c3b71"/><stop offset=".48" stop-color="#3396c8"/>
      <stop offset=".65" stop-color="#070c43"/><stop offset=".92" stop-color="#971ff4"/><stop offset="1" stop-color="#f68bf4"/>
    </linearGradient>
    <linearGradient id="shield-facet" x2=".99" y2=".3">
      <stop stop-color="#19bded"/><stop offset=".16" stop-color="#0f5789"/><stop offset=".49" stop-color="#112356"/>
      <stop offset=".5" stop-color="#0e1649"/><stop offset=".81" stop-color="#261464"/><stop offset="1" stop-color="#8c40ea"/>
    </linearGradient>
    <linearGradient id="shield-highlight" x1=".4" y1="0" x2=".74" y2="1">
      <stop stop-color="#96fbff" stop-opacity=".54"/><stop offset=".27" stop-color="#21bcfb" stop-opacity=".03"/>
      <stop offset=".74" stop-color="#010725" stop-opacity=".4"/><stop offset="1" stop-color="#da73ff" stop-opacity=".55"/>
    </linearGradient>
    <radialGradient id="beam">
      <stop stop-color="#c9ffff"/><stop offset=".1" stop-color="#32e6ff" stop-opacity=".9"/>
      <stop offset=".32" stop-color="#416cff" stop-opacity=".54"/><stop offset="1" stop-color="#5335ff" stop-opacity="0"/>
    </radialGradient>
    <filter id="soft" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="6"/></filter>
    <filter id="spark" x="-150%" y="-150%" width="400%" height="400%"><feGaussianBlur stdDeviation="2.8"/></filter>
    <path id="shield-body" d="M250 22 Q286 43 327 51 L324 103 Q321 158 250 196 Q179 158 176 103 L173 51 Q214 43 250 22Z"/>
    <pattern id="hatch" width="4" height="4" patternUnits="userSpaceOnUse">
      <path d="M0 0H4" stroke="#62dfff" opacity=".45"/>
    </pattern>
    <g id="lock">
      <path d="M235 100V87a15 15 0 1 1 30 0V100" stroke="#b5faff" stroke-width="6"/>
      <path fill="currentColor" fill-rule="evenodd" d="M231 95H269Q275 95 275 101V129Q275 136 269 136H231Q225 136 225 129V101Q225 95 231 95ZM244 111a6 6 0 1 1 9 5.2L254.5 125H245.5L247 116.2A6 6 0 0 1 244 111Z"/>
    </g>
  </defs>

  <g stroke="url(#shield-rim)">
    <circle cx="250" cy="111" r="121" opacity=".12"/>
    <circle cx="250" cy="111" r="112" opacity=".4" stroke-width="3" stroke-dasharray="1 8.774"/>
    <circle cx="250" cy="111" r="103" opacity=".25"/>
    <g class="orbit">
      <circle cx="250" cy="111" r="108" pathLength="100" stroke-width="1.5" stroke-dasharray="12 8 1 2 1 26" stroke-dashoffset="-7"/>
      <circle cx="250" cy="111" r="122" pathLength="100" stroke-dasharray="4 8 16 22" opacity=".54"/>
    </g>
    <path d="M25 118H109L129 98H154M346 124H378L395 107H475" opacity=".38"/>
    <path d="M70 112H102L122 92H135M365 130H382L399 113H430" opacity=".24"/>
    <path d="M246 207H254M14 118H20M480 107H486" stroke-width="2"/>
  </g>
  <g fill="url(#shield-rim)">
    <circle cx="109" cy="118" r="2.3"/><circle cx="395" cy="107" r="2.3"/>
    <circle cx="96" cy="76" r="1.3"/><circle cx="367" cy="162" r="1.4"/>
    <circle cx="324" cy="35" r="1"/><circle cx="126" cy="155" r="1"/>
  </g>
  <ellipse cx="250" cy="211" rx="128" ry="19" fill="url(#beam)" opacity=".68"/>
  <g stroke="url(#shield-rim)">
    <ellipse cx="250" cy="211" rx="83" ry="10" opacity=".45"/>
    <ellipse cx="250" cy="211" rx="63" ry="7" stroke-dasharray="12 5" opacity=".82"/>
    <ellipse cx="250" cy="211" rx="49" ry="4" opacity=".6"/>
  </g>
  <g class="crest" stroke-linejoin="round">
    <use href="#shield-body" stroke="url(#shield-rim)" stroke-width="12" filter="url(#soft)" opacity=".52"/>
    <use href="#shield-body" fill="url(#shield-cut)" stroke="url(#shield-rim)" stroke-width="2" transform="translate(0 6)"/>
    <use href="#shield-body" fill="url(#shield-facet)" stroke="url(#shield-rim)" stroke-width="3"/>
    <use href="#shield-body" fill="url(#shield-highlight)" stroke="#efffff" opacity=".62"/>
    <path d="M250 22V42L191 63L173 51ZM250 196L250 174Q304 145 308 103L327 51L324 103Q321 158 250 196Z" fill="url(#shield-rim)" opacity=".31"/>
    <use href="#shield-body" transform="translate(25 11) scale(.9)" stroke="#000c35" stroke-width="7" opacity=".7"/>
    <use href="#shield-body" transform="translate(25 11) scale(.9)" stroke="url(#shield-rim)" stroke-width="3.5" filter="url(#spark)"/>
    <use href="#shield-body" transform="translate(25 11) scale(.9)" stroke="url(#shield-rim)" stroke-width="2.2" fill="url(#hatch)"/>
    <use href="#shield-body" transform="translate(42.5 18.5) scale(.83)" stroke="#aceaff" stroke-opacity=".32" stroke-width="1"/>
    <path d="M177 51Q219 39 250 22L280 37M177 72L179 103Q182 135 206 157M311 141Q323 123 324 103L326 70"
      stroke="#efffff" stroke-width="1.7" stroke-linecap="round"/>
    <use href="#lock" color="#618eff" filter="url(#soft)"/>
    <use href="#lock" color="#bafaff"/>
    <path d="M226 101Q226 96 232 96H268Q274 96 274 101" stroke="white" stroke-width="2"/>
    <path d="M250 24L251 43L269 34L250 28L235 36L249 34Z" fill="#fff" opacity=".5"/>
  </g>
</svg>

<style>
  svg { display:block; width:100%; height:100%; overflow:visible; }
  .crest { animation:float 5s ease-in-out infinite; }
  .orbit { transform-origin:250px 111px; animation:spin 58s linear infinite; }
  .busy .orbit { animation-duration:3s; }
  .still .crest,.still .orbit { animation:none; }
  @keyframes float { 0%,100%{transform:translateY(-1px)} 50%{transform:translateY(-6px)} }
  @keyframes spin { to { transform:rotate(360deg); } }
  @media(prefers-reduced-motion:reduce){ .crest,.orbit { animation:none; } }
</style>
