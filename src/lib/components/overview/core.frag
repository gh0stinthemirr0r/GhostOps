#version 300 es
precision highp float;
precision highp int;
uniform vec2 uResolution, uMouse;
// Twisted chrome field adapted from the Chase Echoes Audio scene.
uniform float uTime,uScene,uPulse,uQuality;
out vec4 fragColor;
const float pi=3.14159265359;
const vec3 white=vec3(1.);
float tm, spin, twist, angle, breathe, groove;
vec3 hueA,hueB,glint;
mat2 rotate2(float t){float c=cos(t),s=sin(t);return mat2(c,s,-s,c);}
float sat(float x){return clamp(x,0.,1.);}
float sq(float x){return x*x;}
float hash(vec2 p){
 vec3 p3=fract(p.xyx*.1031);p3+=dot(p3,p3.yzx+33.33);return fract((p3.x+p3.y)*p3.z);
}
float noise(vec2 p){
 vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
 return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y);
}
void prepare(){
 tm=uTime;spin=tm*.51;
 hueA=vec3(.001,.73,1.);
 hueB=vec3(.45,.006,1.);
 glint=mix(hueA,hueB,.58);
 angle=.18+.09*sin(.34*tm)+uMouse.x*.17;
 twist=1.62+.47*sin(.38*tm+uScene*1.9)+uPulse*.48;
 breathe=.5+.5*sin(tm*.77);
 groove=.046+.013*cos(uScene*2.15)+.008*sin(tm*.67);
}
vec3 toLocal(vec3 p){
 p.y-=2.30*sq(min(0.,p.y+.814));
 p.y+=1.3*sq(max(0.,p.y-.97));
 p.xy=rotate2(-angle)*p.xy;
 p.xz=rotate2(.19*sin(.41*tm)+.52*uMouse.x+.12)*p.xz;
 p.yz=rotate2(.69+.155*cos(tm*.57)+uMouse.y*.375+.18*sin(uScene*1.53))*p.yz;
 p.x*=.705;
 return p;
}
float field(vec3 p){
 p=toLocal(p);
 float l=length(p.xy);
 float theta=atan(p.y,p.x+1.e-7);
 float mode=1.5-1.5*cos(uScene*1.44);
 float t=theta*2.-spin;
 float harmonic=sin(5.*theta+spin)*.064*mode*.45;
 float wave=.09*sin(t+.23)+.063*sin(3.*theta+.73*spin+uScene)+harmonic;
 vec2 q=vec2(l-(.81+wave+.06*uPulse),p.z-.26*cos(t)-.085*sin(theta*3.-.08*tm));
 q=rotate2(-theta*1.5+twist*.67+.47*sin(3.*theta+spin)-tm*.245)*q;
 float fl=.32+.072*cos(t+1.7)+.028*sin(theta*4.-spin);
 q.y+=.116*sin(6.*q.x)*sin(t*2.+spin);
 float n=q.y/(groove*1.9+.039);
 float lobe=cos(n*6.283);
 vec2 b=abs(q)-vec2(fl-.067+.012*lobe,.099+.021*sin(uScene*2.+.66*tm));
 return min(max(b.x,b.y),0.)+length(max(b,vec2(0.)))-.078;
}
vec3 norm(vec3 p, float eps){
 vec2 k=vec2(1,-1);
 return normalize(k.xyy*field(p+k.xyy*eps)+k.yyx*field(p+k.yyx*eps)+k.yxy*field(p+k.yxy*eps)+k.xxx*field(p+k.xxx*eps));
}
float strip(float dist,float width){return exp(-abs(dist)/width);}
vec3 studio(vec3 r,vec3 p){
 float a=dot(r,normalize(vec3(.6,1.,.21))), b=dot(r,normalize(vec3(-.3,.7,-.42)));
 float sl=r.x+.31*r.y+.19*r.z+sin(p.y*2.+spin)*.085;
 vec3 tint=mix(hueA,hueB,smoothstep(-.7,.76,r.x+.4*p.x+.37*p.z));
 vec3 c=vec3(.0016,.004,.008)+.049*tint*(.56+.44*cos(9.*a+3.*r.z));
 c+=mix(tint,white,.28)*1.12*strip(a-.54,.093);
 c+=mix(hueA,white,.6)*2.2*strip(a-.72,.019);
 c+=hueB*.72*strip(a+.41,.105);
 c+=.52*mix(tint,white,.15)*smoothstep(.83,.97,b);
 c+=mix(hueA,white,.45)*2.18*strip(sl+.76,.036);
 c+=tint*.2*strip(sl+.67,.08);
 c+=mix(hueB,white,.4)*1.72*strip(b+.62,.052);
 c+=tint*1.2*strip(r.y+.82,.024);
 c+=vec3(1.,.82,.74)*.66*strip(a+.135,.012);
 return c;
}
vec3 surface(vec3 p,vec3 rd,float d){
 vec3 n=norm(p,.0023);
 float facing=sat(dot(-rd,n));float edge=pow(1.-facing,3.);
 vec3 r=reflect(rd,n);
 vec3 l=toLocal(p);
 float theta=atan(l.y,l.x);
 float t=smoothstep(-1.1,1.1,p.x-.43*p.y+.32*sin(.82*tm+r.y));
 vec3 tint=mix(hueA,hueB,sat(t));
 vec3 spec=studio(r,p);
 float d1=field(p+.065*n),d2=field(p+.195*n);
 float ao=.36+.64*sat(d1*8.+2.18*d2);
 float accent=.56+.44*cos(3.*theta-1.54*tm+2.*r.y);
 float band=.55+.45*cos(14.*p.y+11.*n.x+3.*r.y+2.*r.z+sin(spin));
 vec3 duochrome=mix(hueA,hueB,sat(t+.33*sin(4.*facing+3.6*n.x+2.95*n.z-.26*tm)));
 duochrome=mix(duochrome, vec3(1.,.015,.38),smoothstep(.65,1.4,p.x-.34*p.y)*.88);
 vec3 c=spec*(.57+1.25*edge)*mix(duochrome,white,.14+.61*accent);
 c+=.085*band*mix(duochrome,white,.17)*smoothstep(-.5,.8,r.y);
 c+=mix(hueA,hueB,t)*sat(.35+.65*sin(3.5*p.x+1.9*n.y+1.4*n.x+spin))*pow(sat(1.-abs(r.y+.2)),10.)*.37;
 c+=vec3(1.,.85,.96)*.90*strip(r.x+.38*r.y+.09,.028);
 float wave=.5+.5*sin(4.6*theta+2.5*r.x+1.8*tm);
 c+=.014*duochrome*(.4+.6*accent)+.013*hueB*wave;
 c+=duochrome*(.62+1.21*wave)*edge;
 c+=.012*vec3(1.,.49,.24)*smoothstep(.6,.92,r.y);
 c+=uPulse*.31*mix(hueA,white,.4)*exp(-7.*abs(p.x+1.75-3.5*(1.-uPulse)));
 float ridge = pow(.5+.5*cos(66.*l.z+7.*sin(theta*2.+.19*tm)),22.);
 c *= .74+.26*ridge;
 c += (ridge*.14+.21*edge)*duochrome;
 c *= mix(vec3(.20,1.1,1.5),vec3(1.57,.28,1.55),t);
 c = max(c-.013,0.)*1.53;
 return c*ao;
}
float dust(vec2 uv,float den,float ph){
 vec2 p=uv*den+vec2(.17*tm*ph,-.104*tm);
 vec2 cell=floor(p);float h=hash(cell);
 vec2 f=fract(p)-.2-.6*vec2(hash(cell+37.9),hash(cell+6.2));
 return step(.70,h)*exp(-dot(f,f)*mix(80.,490.,h))*pow(h,9.)*(.4+.6*sq(cos(ph*tm*.64+h*90.)));
}
vec3 ether(vec2 uv,float asp){
 float x=uv.x,y=uv.y;
 vec3 col=vec3(.001,.00182,.0036);
 float strength=exp(-1.9*x*x-3.34*sq(y+.05));
 vec3 tint=mix(hueA,hueB,smoothstep(-.95,.6,x+.18*sin(tm*.39)));
 col+=strength*.037*tint;
 float mist=noise(uv*vec2(3.1,4.5)+vec2(.22*tm,-.04*tm))*.56+.44*noise(uv*vec2(8.,8.1)+vec2(-tm*.04,.18*tm));
 col+=.009*tint*mist*exp(-sq(y/.24));
 col+=.29*(.42*white+.58*tint)*(dust(uv,17.,1.)+.6*dust(uv,36.,1.4))*(.3+.7*strength);
 float energy=0.,body=0.;
 float away=smoothstep(.24,.54,abs(x))*(1.-.65*smoothstep(.7,1.55,abs(x)));
 float ac=  .105*sin(x*5.65+.67*tm+uMouse.x*.77)+.05*cos(x*10.-tm*.39)-.012;
 float bc= -.100*sin(x*4.3+.53*tm+.42*uMouse.x)+.042*sin(x*8.4+tm*.44)-.01;
 float cc=  .037*cos(x*5.+tm*.38+uMouse.y*.53);
 float dye=.74+.26*cos(1.52*uScene);
 float zoom=(.9+uPulse*dye*.84);
 float middle=.5*(ac+bc)*zoom;
 float spread=max(abs(ac-bc)*zoom,.004);
 float t=2.*(y-middle)/spread;
 float gate=exp(-18.*max(0.,abs(t)-1.));
 float wv=sin(x*8.-tm*.88+t*1.9)*.31+sin(x*3.45+tm*.7+t*4.)*.32;
 float lobe=pow(.5+.5*cos(3.14159*(t*21.+wv*3.+cc*11.)),4.);
 float ribbon=1.-smoothstep(.25,1.25,abs(t));
 float focus=exp(-8.*abs(abs(t)-.91));
 float alpha=smoothstep(0.,.038,spread);
 energy=2.6*alpha*(.021*focus+.013*lobe*sat(uResolution.y*spread/45.)+.002*ribbon)*gate;
 body=.029*exp(-85.*abs(y-middle))*exp(-26.*spread);
 body+=.006*exp(-45.*abs(y-.75*ac+cc))*sat(cos(tm*.68+x*7.));
 float hot=exp(-sq(5.*(abs(x)-1.29*(1.-uPulse))))*uPulse;
 col+=mix(tint,white,.18)*(energy+body)*away*(1.+hot*9.);
 col+=.007*tint*exp(-18.*abs(y+.021));
 return col;
}
void main(){
 prepare();
 float asp=uResolution.x/uResolution.y;
 vec2 uv=(gl_FragCoord.xy-.5*uResolution.xy)/uResolution.y;
 vec2 screen=uv-vec2(0.,.014);
 vec3 base=ether(screen,asp);
 screen.x*=.87;
 float scale=2.78;
 vec3 ro=vec3(0.,.48,5.7);
 vec3 ahead=normalize(-ro);
 vec3 up=normalize(cross(vec3(1.,0.,0.),ahead));
 vec3 rd=normalize(ahead*5.7+vec3(screen.x*scale,0,0)+up*screen.y*scale);
 float attenuation=1.;
 float t0=-dot(ro,rd);
 float h=t0*t0-dot(ro,ro)+3.83;
 vec3 col=base;
 if(h>0.){
  float bound=sqrt(h);
  float t=max(0.,t0-bound);float limit=t0+bound;
  float closest=1.;
  for(int j=0;j<108;j++){
   vec3 p=ro+t*rd;float d=field(p);
   closest=min(closest,d);
   if(d<.0015){
    col=base*(1.-attenuation)+surface(p,rd,d)*attenuation;
    break;
   }
   t+=d*mix(.48,.267,smoothstep(.75,1.26,abs(p.y)));
   if(t>limit||j>80&&uQuality<.5)break;
  }
  col+=attenuation*(.009+uPulse*.06)*mix(hueA,hueB,smoothstep(-.4,.4,screen.x))*exp(-16.*max(0.,closest));
 }
 col*=1.-.45*smoothstep(.42,.57,abs(uv.y));
 col=1.-exp(-1.38*max(col-.0028,vec3(.00095,.0011,.0016)));
 col=pow(col,vec3(.46));
 col+=(hash(gl_FragCoord.xy)-.5)*.018;
 fragColor=vec4(col,1);
}


