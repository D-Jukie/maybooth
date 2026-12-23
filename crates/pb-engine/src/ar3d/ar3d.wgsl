// Render in camera coordinates (+Z away from viewer). The engine's UNORM
// buffers contain display-referred RGB, including the resolved overlay.
struct Globals { rect: vec4f, frame: vec4f, flags: vec4f }
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var sm: sampler;
@group(0) @binding(2) var scene: texture_2d<f32>;
@group(0) @binding(3) var mask: texture_2d<f32>;
@group(0) @binding(4) var room: texture_2d<f32>;
@group(0) @binding(5) var layer: texture_2d<f32>;
@group(0) @binding(6) var shadow: texture_2d<f32>;

struct Quad { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn screen(@builtin(vertex_index) i:u32)->Quad {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Quad(vec4f(uv.x*2.-1.,1.-uv.y*2.,0.,1.),uv);
}
fn linear(c:vec3f)->vec3f {
    return select(pow((c+.055)/1.055,vec3f(2.4)),c/12.92,c<=vec3f(.04045));
}
fn display(c:vec3f)->vec3f {
    return select(1.055*pow(max(c,vec3f(0.)),vec3f(1./2.4))-.055,c*12.92,c<=vec3f(.0031308));
}
fn luma(c:vec3f)->f32 { return dot(c,vec3f(.2126,.7152,.0722)); }
fn hash(p:vec2f)->f32 {
    var t=fract(p.xyx*vec3f(.1031,.103,.0973));
    t+=dot(t,t.yzx+33.33);
    return fract((t.x+t.y)*t.z)-.5;
}
@fragment fn environment(q:Quad)->@location(0) vec4f {
    var rgb=vec3f(0.);
    let stepUV=max(1./g.frame.xy,vec2f(1./96.,1./54.));
    for(var y=-1;y<=1;y++) { for(var x=-1;x<=1;x++) {
        rgb+=linear(textureSampleLevel(scene,sm,q.uv+vec2f(f32(x),f32(y))*stepUV,0.).rgb);
    }}
    return vec4f(rgb/9.,1.);
}

struct Surface {
    @builtin(position) pos:vec4f,
    @location(0) local:vec3f,
    @location(1) normal:vec3f,
    @location(2) rgba:vec4f,
    @location(3) data:vec4f,
    @location(4) @interpolate(flat) kind:u32,
    @location(5) @interpolate(flat) shell:f32,
    @location(6) @interpolate(flat) imported:u32,
}
@vertex fn model(@location(0) p:vec3f,@location(1) normal:vec3f,@location(2) rgba:vec4f,@location(3) props:vec4u,
                 @location(4) x:vec4f,@location(5) y:vec4f,@location(6) z:vec4f,@location(7) origin:vec4f,@location(8) nose:vec4f)->Surface {
    let rot=mat3x3f(x.xyz,y.xyz,z.xyz);
    let k=props.y;
    var v=rot*p;
    if z.w>0. {
        // The interpolated local position stays at the root of a strand.
        // Comb up the ear and down the cuff. A little curl breaks up the silhouette.
        let t=z.w;
        let swirl=vec3f(sin(p.y*53.+p.z*42.),cos(p.x*48.-p.z*17.),sin(p.x*44.+p.y*15.));
        let down=select(.44,-.68,k==15u || k==18u);
        let comb=vec3f(.16*sign(p.x),down,-.13)+.41*swirl;
        let tangent=comb-normal*dot(normal,comb);
        let length=select(select(.026,.041,k==17u),.009,k==18u);
        v+=rot*(normal+tangent*(.6+.62*t))*(length*t);
    }
    if k==0u {v=p;}
    if k==11u {v+=nose.xyz;}
    let w=select(1.+v.z*y.w,1.,k==0u);
    let uv=(origin.xy-g.rect.xy+origin.z*v.xy/w)/g.rect.zw;
    // Larger heads occlude smaller ones where silhouettes overlap.
    let depth=clamp(.5 + .115*v.z - .21*log2(origin.z/g.frame.z),.001,.999);
    return Surface(vec4f(uv.x*2.-1.,1.-uv.y*2.,depth,1.)*w,p,rot*normal,rgba,vec4f(f32(props.x)/255.,x.w*(1.-f32(props.z)/255.),origin.z,x.z),k,z.w,props.w);
}
fn probe(uv:vec2f)->vec3f {return textureSampleLevel(room,sm,uv,0.).rgb;}
fn ggx(nl:f32,nv:f32,nh:f32,r:f32)->f32 {
    let a2=r*r*r*r;
    let d=nh*nh*(a2-1.)+1.;
    let k=(r+1.)*(r+1.)*.125;
    return a2/(3.14159*d*d*4.*mix(nl,1.,k)*mix(nv,1.,k)+.00001);
}
@fragment fn shade(f:Surface)->@location(0) vec4f {
    let k=f.kind;
    // A transparent premultiplied fragment writes only depth for face & skull.
    if k==0u || k==13u {return vec4f(0.);}
    let pixel=f.pos.xy+g.rect.xy;
    let uv=pixel/g.frame.xy;
    let p=f.local;
    var alpha=f.data.y;
    let metal=f.data.x;
    let rough=f.rgba.w;
    let view=normalize(vec3f((.5-uv)*.22,-1.));
    var n=normalize(f.normal+vec3f(0.,0.,.00001));
    if dot(n,view)<0. {n=-n;}
    let noise=hash(pixel);
    let grain=hash(floor((p.xy+p.z*vec2f(.41,.78))*vec2f(226.,89.)));
    var base=linear(f.rgba.xyz);
    if k>=15u {
        // Fixed object-space cells keep fibres coherent across layers and frames.
        let t=f.shell;
        let cell=floor(p*398.);
        let seed=hash(cell.xy+cell.z*vec2f(7.,31.))+.5;
        let tuft=hash(floor((p.xy+p.z*vec2f(.65,.28))*72.));
        let density=seed+.27*tuft;
        if t>0. {
            if density<t*.86+.12 || dot(f.normal,view)< -.28 {discard;}
            alpha*=saturate((density-t*.86-.12)*6.)*(.83-.47*t);
        }
        n=normalize(n+vec3f(seed-.5,grain,tuft)*.45);
        let rim=1.-abs(dot(n,view));
        base*=.58+.5*t+.24*tuft+.27*seed;
        base+=vec3f(.046,.039,.033)*rim*rim*(.45+t);
    }
    if k==2u || k==3u {
        let fur=k==3u;
        let amount=select(.18,.39,fur);
        n=normalize(n+vec3f(grain,noise,grain*noise)*amount);
        base*=1.+amount*(grain+noise*.58);
        if fur {base+=vec3f(.075)*pow(1.-abs(dot(n,view)),2.);}
    }
    if k==9u && f.imported!=0u {
        let uvw=(p.xy+p.z*vec2f(.61,.32))*vec2f(148.,325.);
        let weave=sin(uvw.x)*sin(uvw.y);
        base*=1.+.09*weave+.08*noise;
        n=normalize(n+vec3f(weave,grain,noise)*.12);
    }
    if k==9u && f.imported==0u {
        let d=p.xz-vec2f(0.,.422);
        let a=atan2(d.x,d.y);
        let ribs=sin(a*72.);
        let fibers=sin(a*324.+sin(length(d)*72.)*.23);
        let aa=smoothstep(24.,115.,length(d)*f.data.z);
        base*=.98+.064*ribs+aa*.055*fibers+.08*noise;
        n=normalize(n+vec3f(d.y,0.,-d.x)*.095*ribs);
    }
    if g.flags.z>.5 && p.z>.12 {
        let hair=textureSampleLevel(mask,sm,uv,0.).g;
        // A visible temple crosses in front of the sideburn on a turned head.
        let near=smoothstep(.08,.48,-f.data.w*sign(p.x));
        let throughHair=smoothstep(.14,.57,p.z)*smoothstep(.2,.82,hair)*(1.-near);
        alpha*=1.-max(throughHair,smoothstep(.67,.794,p.z));
    }
    if g.flags.w>.5 && p.z>.28 {
        // Hair in front of the far side of a brim or the rear of a crown.
        let matte=textureSampleLevel(mask,sm,uv,0.);
        var behind=smoothstep(.42,.71,p.z);
        if f.imported!=0u {
            // A turned hat still covers the hair on the near side.
            let near=smoothstep(.08,.47,-f.data.w*sign(p.x));
            behind*=1.-near*(1.-smoothstep(.72,1.05,p.z));
        }
        alpha*=1.-behind*smoothstep(.18,.78,matte.g+matte.r);
    }
    if g.flags.y>.5 && k!=11u {
        let hair=textureSampleLevel(mask,sm,uv,0.).g;
        if k==14u {
            let skin=textureSampleLevel(mask,sm,uv,0.).r;
            let side=smoothstep(-.665,-.5,p.y);
            let behind=smoothstep(.28,.55,p.z);
            alpha*=(1.-smoothstep(.14,.78,hair+skin)*behind*side)*(1.-smoothstep(-.56,-.36,p.y));
        } else {
            let root=smoothstep(-.68,-.43,p.y)*smoothstep(.08,.38,p.z);
            alpha*=1.-smoothstep(.2,.87,hair)*root*.96;
        }
    }
    let left=probe(vec2f(.16,.29));
    let right=probe(vec2f(.84,.29));
    let upper=probe(vec2f(.52,.13));
    let lower=probe(vec2f(.49,.89));
    let avg=(left+right+upper+lower)*.25;
    let key=normalize(vec3f(clamp((luma(right)-luma(left))*2.1-.34,-1.,1.),clamp(luma(lower)-luma(upper)-.71,-1.3,-.24),-.84));
    let exposure=clamp(.59+.98*sqrt(luma(avg)),.57,1.04);
    let light=(vec3f(.81)+avg*.37)*exposure;
    let nv=saturate(dot(n,view));
    let nl=saturate(dot(n,key));
    let h=normalize(key+view);
    let nh=saturate(dot(n,h));
    let refl=reflect(-view,n);
    let reflected=probe(vec2f(.5)+refl.xy*.49);
    // Soft window and narrow strip reflected in the lacquer and metal.
    let win=1.-smoothstep(.038,.153,abs(refl.x+.39+.09*refl.y));
    let box=win*(1.-smoothstep(.14,.21,abs(refl.y+.34)));
    let strip=(1.-smoothstep(.023,.065,abs(refl.x-.52)))*saturate(.63-refl.y);
    let env=mix(reflected,avg,rough*.73)+vec3f(.044+.38*saturate(-refl.y)+(.32+1.1*luma(upper))*box+.7*strip);
    let fresnel=pow(1.-nv,5.);
    if k>=5u && k<=7u {
        if f.imported!=0u {
            let amount=select(select(.34,.78,k==6u),.085,k==7u);
            let opacity=clamp(amount+.52*fresnel+.06*box,.04,.98);
            let tint=base*select(1.,.065,k==6u)*exposure;
            let reflection=env*(.055+.32*fresnel)*(1.-.58*rough);
            return vec4f(display(tint+reflection/opacity)*opacity,opacity)*alpha;
        }
        if k==6u {
            // Neutral smoke gradient, with the room and a soft window in reflection.
            let down=smoothstep(-.128,.192,p.y);
            let tint=mix(vec3f(.033,.032,.047),vec3f(.004,.005,.009),down);
            let sky=1.-smoothstep(.06,.31,abs(refl.x+.42+.16*refl.y));
            let pane=sky*(1.-smoothstep(.08,.36,abs(refl.y+.27)));
            let fres=.042+.958*fresnel;
            let glass=mix(reflected,avg,.17)+(.28+.72*luma(upper))*pane+.08*saturate(-refl.y);
            let opacity=saturate(.625+.215*down+.36*fres);
            return vec4f(display(tint*exposure+glass*fres/opacity)*opacity,opacity)*alpha;
        }
        let tint=vec3f(.81,.016,.136);
        let a=select(.31,.08,k==7u);
        let opacity=clamp(a-.35*p.y+.44*fresnel+box*.048,.04,.96);
        let sheen=1.-smoothstep(.016,.052,abs(refl.x*.52+refl.y+.23));
        let c=select(tint*exposure,vec3f(.42,.63,.92),k==7u)+(env*(.068+.25*fresnel)+(.036*sheen+.014)*saturate(.58-p.y*3.))/opacity;
        return vec4f(display(c)*opacity,opacity)*alpha;
    }
    let f0=mix(vec3f(.042),base,metal);
    let spec=mix(f0,vec3f(1.),fresnel);
    let diffuse=base*(1.-metal)*(.285+.82*nl+.11*saturate(-n.y)+avg*.14)*light;
    let shine=ggx(nl,nv,nh,max(.185,rough));
    var color=diffuse+spec*(env*(1.-.62*rough)+light*nl*min(shine*.44,7.));
    if k==1u || k==8u || k==11u || k==12u {
        color+=.04*light*(min(ggx(nl,nv,nh,.21)*nl,12.)*.45+env*.47);
    }
    if k>=15u {
        // Fixed object-space cells keep fibres coherent across layers and frames.
        let t=f.shell;
        let cell=floor(p*398.);
        let seed=hash(cell.xy+cell.z*vec2f(7.,31.))+.5;
        let tuft=hash(floor((p.xy+p.z*vec2f(.65,.28))*72.));
        let density=seed+.27*tuft;
        if t>0. {
            if density<t*.86+.12 || dot(f.normal,view)< -.28 {discard;}
            alpha*=saturate((density-t*.86-.12)*6.)*(.83-.47*t);
        }
        n=normalize(n+vec3f(seed-.5,grain,tuft)*.45);
        let rim=1.-abs(dot(n,view));
        base*=.58+.5*t+.24*tuft+.27*seed;
        base+=vec3f(.046,.039,.033)*rim*rim*(.45+t);
    }
    if k==2u || k==3u {color*=.88+.12*saturate(-n.y+.5);}
    if k==8u {color+=base*(.07+.82*abs(refl.x))+.37*env*env;}
    if k==10u {color+=base*.21;}
    if k==4u {color+=base*(.82+.14*sin(g.frame.w*2.));}
    if k==12u {color+=vec3f(.96,.59,.088)*(.68+.12*sin(g.frame.w*2.));}
    // Compress highlights without clipping white wool or straw in bright rooms.
    let bright=max(color-.78,vec3f(0.));
    color=min(color,vec3f(.78))+bright/(1.+bright*4.5);
    return vec4f(display(color)*alpha,alpha);
}

@fragment fn penumbra(q:Quad)->@location(0) f32 {
    let stepUV=max(2.,g.frame.z*.0085)/g.rect.zw;
    var a=0.;
    for(var j=-2;j<=2;j++){for(var i=-2;i<=2;i++){
        let d=vec2f(f32(i),f32(j));
        a+=textureSampleLevel(layer,sm,q.uv+d*stepUV,0.).a*exp(-.35*dot(d,d));
    }}
    return a*.118;
}
@fragment fn composite(q:Quad)->@location(0) vec4f {
    let texel=1./g.rect.zw;
    let uv=q.pos.xy/g.frame.xy;
    let cut=textureSampleLevel(layer,sm,q.uv,0.);
    let c=.64*cut+.09*(textureSampleLevel(layer,sm,q.uv+texel*vec2f(.9,0.),0.)+
        textureSampleLevel(layer,sm,q.uv-texel*vec2f(.9,0.),0.)+
        textureSampleLevel(layer,sm,q.uv+texel*vec2f(0.,.9),0.)+
        textureSampleLevel(layer,sm,q.uv-texel*vec2f(0.,.9),0.));
    let shift=texel*g.frame.z*vec2f(.007,.026);
    let a=textureSampleLevel(shadow,sm,q.uv-shift,0.).r;
    let b=textureSampleLevel(shadow,sm,q.uv-.34*shift,0.).r;
    let m=textureSampleLevel(mask,sm,uv,0.);
    let contact=saturate(m.r+m.g+m.a)*(.29*a+.16*b);
    let halo=g.flags.x;
    let opacity=mix(contact,b*.47,halo)*(1.-c.a);
    let grain=hash(q.pos.xy)*.022*c.a;
    return vec4f(c.rgb+grain+halo*opacity*vec3f(1.,.75,.25),c.a+opacity);
}
