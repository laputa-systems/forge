#!/usr/bin/env python3
"""Real codec public-signature and unique default-feature manifest interventions."""
import random
import subprocess

from matrix_v4 import ARM, Workspace, arguments, equivalent, replace_once, report, test_command

OLD="""    pub fn from_suffix(name: &[u8]) -> Option<Self> {"""
NEW="""    pub fn from_suffix<T: AsRef<[u8]>>(name: T) -> Option<Self> {
        let name = name.as_ref();"""
BASE_CALL="""    let public_signature: fn(&[u8]) -> Option<Codec> = Codec::from_suffix;
    assert_eq!(public_signature(b"log.tgz"), Some(Codec::Gzip));"""
EDIT_CALL="""    let public_signature: fn(Vec<u8>) -> Option<Codec> = Codec::from_suffix::<Vec<u8>>;
    assert_eq!(public_signature(b"log.tgz".to_vec()), Some(Codec::Gzip));"""

def oracle(features):
    enabled=", ".join(f'("{s}", cfg!(feature = "{s}"))' for s in features)
    return """
#[test]
fn r1_codec_contract_oracle() {
""" + BASE_CALL + f"""
    let feature_flags = [{enabled}];
    let editor = std::env::var("R1_EDITOR_STATE").unwrap();
    for (name, enabled) in feature_flags {{
        assert_eq!(enabled, name == editor);
    }}
    assert!(cfg!(feature = "full"));
}}
"""

def main(args):
    assert args.suite=="codec" and args.rounds==10
    args.raw.mkdir()
    p=args.output/"codec-contract-source"
    subprocess.run(["git","-C",str(args.repo),"worktree","add","--detach",str(p),
                    Workspace("codec",args.repo).spec["commit"]],check=True)
    w=Workspace("codec",p)
    c,t=w.spec["files"]
    m="crates/xsh-codec/Cargo.toml"
    w.spec=w.spec|{"files":[c,t,m]}
    originals={f:(p/f).read_text() for f in (c,t,m)}
    features=[f"r1-manifest-{b:02}" for b in range(1,11)]
    manifest=replace_once(originals[m],'default = ["full"]',
        'default = ["full"]\n'+''.join(f'{f} = []\n' for f in features).rstrip())
    baseline={c:originals[c],t:originals[t]+oracle(features),m:manifest}
    sig=baseline|{c:replace_once(baseline[c],OLD,NEW),t:replace_once(baseline[t],BASE_CALL,EDIT_CALL)}
    def state(kind,b):
        x=baseline if kind=="baseline" else (sig if kind=="signature" else baseline|{
            m:replace_once(manifest,'default = ["full"]',f'default = ["full", "{features[b-1]}"]')})
        for f,s in x.items():
            q=p/f
            if q.read_text()!=s:q.write_text(s)
        return "base" if kind=="baseline" else ("signature" if kind=="signature" else features[b-1])
    def run(b,arm,label,kind):
        st=state(kind,b)
        d=test_command(w,args.output/f"codec-contract-{arm}",arm,st,args.raw,f"{b}-{label}-{arm}",args)
        assert len(d["test_names"])==14 and "r1_codec_contract_oracle" in d["test_names"]
        if kind!="baseline":
            assert d["cargo_artifacts_rebuilt"].count("xsh_codec")>=1 and "gzip_profile" in d["cargo_artifacts_rebuilt"]
        return d
    def record(b,label,order,arms):
        equivalent(arms)
        report(args.raw/"samples.jsonl",{"block":b,"scenario":label,"order":order,"arms":arms})
    rng=random.Random(32570)
    first={}
    try:
        arms=list(ARM)
        record(0,"contract_prefetched_cold",arms,{a:run(0,a,"first","baseline") for a in arms})
        for b in range(1,11):
            scenarios=["signature","manifest"]
            rng.shuffle(scenarios)
            for kind in scenarios:
                flip=rng.choice((True,False)) if b%2 else not first[kind]
                first[kind]=flip
                order=list(reversed(arms)) if flip else arms
                rows={}
                for a in order:
                    run(b,a,"reset-"+kind,"baseline")
                    rows[a]=run(b,a,kind,kind)
                record(b,"contract_"+kind,order,rows)
                print(b,kind,{a:round(r["wall_ns"]/1e9,3) for a,r in rows.items()},flush=True)
    finally:
        for f,s in originals.items():
            (p/f).write_text(s)

if __name__=="__main__":
    main(arguments())
