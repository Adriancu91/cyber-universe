//! Made by `tools/gen_exact.py`; not to be changed by hand.

pub type D = (f64, f64);
const fn b(x: u64) -> f64 {
    f64::from_bits(x)
}
pub const LN2: D = (b(0x3fe62e42fefa39ef), b(0x3c7abc9e3b39803f));
pub const INV_LN2: D = (b(0x3ff71547652b82fe), b(0x3c7777d0ffda0d24));
pub const INV_LN10: D = (b(0x3fdbcb7b1526e50e), b(0x3c695355baaafad3));
pub const PI: D = (b(0x400921fb54442d18), b(0x3ca1a62633145c07));
pub const HALF_PI: D = (b(0x3ff921fb54442d18), b(0x3c91a62633145c07));
pub const THIRD: D = (b(0x3fd5555555555555), b(0x3c75555555555555));
/// ln 2 / 32: the first 32 bits, and the rest.
pub const LN2_32_A: f64 = b(0x3f962e42fee00000);
pub const LN2_32_B: D = (b(0x3d9a39ef35793c76), b(0x3a3cc01f97b57a08));
/// ln 2: the first 40 bits, and the rest.
pub const LN2_A: f64 = b(0x3fe62e42fefa2000);
pub const LN2_B: D = (b(0x3d69ef35793c7673), b(0x398f97b57a079a19));
/// pi / 2 in pieces of 33 bits.
pub const HALF_PI_PARTS: [f64; 6] = [b(0x3ff921fb54400000), b(0x3dd0b4611a600000), b(0x3ba3198a2e000000), b(0x397b839a25200000), b(0x3712704453300000), b(0x350cc74020bbea64)];
/// The bits of 2 / pi after the point.
pub const TWO_OVER_PI: [u64; 21] = [0xa2f9836e4e441529, 0xfc2757d1f534ddc0, 0xdb6295993c439041, 0xfe5163abdebbc561, 0xb7246e3a424dd2e0, 0x06492eea09d1921c, 0xfe1deb1cb129a73e, 0xe88235f52ebb4484, 0xe99c7026b45f7e41, 0x3991d639835339f4, 0x9c845f8bbdf9283b, 0x1ff897ffde05980f, 0xef2f118b5a0a6d1f, 0x6d367ecf27cb09b7, 0x4f463f669e5fea2d, 0x7527bac7ebe5f17b, 0x3d0739f78a5292ea, 0x6bfb5fb11f8d5d08, 0x56033046fc7b6bab, 0xf0cfbc209af4361d, 0xa9e391615ee61b08];
/// 2^(i/32)
pub const EXP: [D; 32] = [
    (b(0x3ff0000000000000), b(0x0000000000000000)), (b(0x3ff059b0d3158574), b(0x3c8d73e2a475b465)),
    (b(0x3ff0b5586cf9890f), b(0x3c98a62e4adc610b)), (b(0x3ff11301d0125b51), b(0xbc96c51039449b3a)),
    (b(0x3ff172b83c7d517b), b(0xbc819041b9d78a76)), (b(0x3ff1d4873168b9aa), b(0x3c9e016e00a2643c)),
    (b(0x3ff2387a6e756238), b(0x3c99b07eb6c70573)), (b(0x3ff29e9df51fdee1), b(0x3c8612e8afad1255)),
    (b(0x3ff306fe0a31b715), b(0x3c86f46ad23182e4)), (b(0x3ff371a7373aa9cb), b(0xbc963aeabf42eae2)),
    (b(0x3ff3dea64c123422), b(0x3c8ada0911f09ebc)), (b(0x3ff44e086061892d), b(0x3c489b7a04ef80d0)),
    (b(0x3ff4bfdad5362a27), b(0x3c7d4397afec42e2)), (b(0x3ff5342b569d4f82), b(0xbc807abe1db13cad)),
    (b(0x3ff5ab07dd485429), b(0x3c96324c054647ad)), (b(0x3ff6247eb03a5585), b(0xbc9383c17e40b497)),
    (b(0x3ff6a09e667f3bcd), b(0xbc9bdd3413b26456)), (b(0x3ff71f75e8ec5f74), b(0xbc816e4786887a99)),
    (b(0x3ff7a11473eb0187), b(0xbc841577ee04992f)), (b(0x3ff82589994cce13), b(0xbc9d4c1dd41532d8)),
    (b(0x3ff8ace5422aa0db), b(0x3c96e9f156864b27)), (b(0x3ff93737b0cdc5e5), b(0xbc675fc781b57ebc)),
    (b(0x3ff9c49182a3f090), b(0x3c7c7c46b071f2be)), (b(0x3ffa5503b23e255d), b(0xbc9d2f6edb8d41e1)),
    (b(0x3ffae89f995ad3ad), b(0x3c97a1cd345dcc81)), (b(0x3ffb7f76f2fb5e47), b(0xbc75584f7e54ac3b)),
    (b(0x3ffc199bdd85529c), b(0x3c811065895048dd)), (b(0x3ffcb720dcef9069), b(0x3c7503cbd1e949db)),
    (b(0x3ffd5818dcfba487), b(0x3c82ed02d75b3707)), (b(0x3ffdfc97337b9b5f), b(0xbc91a5cd4f184b5c)),
    (b(0x3ffea4afa2a490da), b(0xbc9e9c23179c2893)), (b(0x3fff50765b6e4540), b(0x3c99d3e12dd8a18b)),
];
/// About 1 / (1 + i/128), with few bits (twice that from i = 53 on).
pub const INV: [f64; 128] = [b(0x3ff0000000000000), b(0x3fefa00000000000), b(0x3fef600000000000), b(0x3fef200000000000), b(0x3feef00000000000), b(0x3feeb00000000000), b(0x3fee700000000000), b(0x3fee400000000000), b(0x3fee000000000000), b(0x3fedd00000000000), b(0x3fed900000000000), b(0x3fed600000000000), b(0x3fed200000000000), b(0x3fecf00000000000), b(0x3fecc00000000000), b(0x3fec900000000000), b(0x3fec600000000000), b(0x3fec200000000000), b(0x3febf00000000000), b(0x3febc00000000000), b(0x3feb900000000000), b(0x3feb600000000000), b(0x3feb300000000000), b(0x3feb100000000000), b(0x3feae00000000000), b(0x3feab00000000000), b(0x3fea800000000000), b(0x3fea500000000000), b(0x3fea300000000000), b(0x3fea000000000000), b(0x3fe9d00000000000), b(0x3fe9b00000000000), b(0x3fe9800000000000), b(0x3fe9600000000000), b(0x3fe9300000000000), b(0x3fe9100000000000), b(0x3fe8e00000000000), b(0x3fe8c00000000000), b(0x3fe8a00000000000), b(0x3fe8700000000000), b(0x3fe8500000000000), b(0x3fe8300000000000), b(0x3fe8000000000000), b(0x3fe7e00000000000), b(0x3fe7c00000000000), b(0x3fe7a00000000000), b(0x3fe7800000000000), b(0x3fe7500000000000), b(0x3fe7300000000000), b(0x3fe7100000000000), b(0x3fe6f00000000000), b(0x3fe6d00000000000), b(0x3fe6b00000000000), b(0x3ff6900000000000), b(0x3ff6700000000000), b(0x3ff6500000000000), b(0x3ff6300000000000), b(0x3ff6180000000000), b(0x3ff5f80000000000), b(0x3ff5d80000000000), b(0x3ff5b80000000000), b(0x3ff5a00000000000), b(0x3ff5800000000000), b(0x3ff5600000000000), b(0x3ff5480000000000), b(0x3ff5280000000000), b(0x3ff5100000000000), b(0x3ff4f00000000000), b(0x3ff4d80000000000), b(0x3ff4c00000000000), b(0x3ff4a00000000000), b(0x3ff4880000000000), b(0x3ff4700000000000), b(0x3ff4500000000000), b(0x3ff4380000000000), b(0x3ff4200000000000), b(0x3ff4080000000000), b(0x3ff3f00000000000), b(0x3ff3d80000000000), b(0x3ff3c00000000000), b(0x3ff3a80000000000), b(0x3ff3900000000000), b(0x3ff3780000000000), b(0x3ff3600000000000), b(0x3ff3480000000000), b(0x3ff3300000000000), b(0x3ff3180000000000), b(0x3ff3000000000000), b(0x3ff2e80000000000), b(0x3ff2d80000000000), b(0x3ff2c00000000000), b(0x3ff2a80000000000), b(0x3ff2900000000000), b(0x3ff2800000000000), b(0x3ff2680000000000), b(0x3ff2500000000000), b(0x3ff2400000000000), b(0x3ff2280000000000), b(0x3ff2180000000000), b(0x3ff2000000000000), b(0x3ff1f00000000000), b(0x3ff1d80000000000), b(0x3ff1c80000000000), b(0x3ff1b00000000000), b(0x3ff1a00000000000), b(0x3ff1880000000000), b(0x3ff1780000000000), b(0x3ff1680000000000), b(0x3ff1500000000000), b(0x3ff1400000000000), b(0x3ff1300000000000), b(0x3ff1180000000000), b(0x3ff1080000000000), b(0x3ff0f80000000000), b(0x3ff0e80000000000), b(0x3ff0d00000000000), b(0x3ff0c00000000000), b(0x3ff0b00000000000), b(0x3ff0a00000000000), b(0x3ff0900000000000), b(0x3ff0780000000000), b(0x3ff0680000000000), b(0x3ff0580000000000), b(0x3ff0480000000000), b(0x3ff0380000000000), b(0x3ff0280000000000), b(0x3ff0180000000000), b(0x3ff0000000000000)];
/// -ln of those
pub const LOG: [D; 128] = [
    (b(0x0000000000000000), b(0x0000000000000000)), (b(0x3f882448a388a2aa), b(0x3c104b16137f09a0)),
    (b(0x3f9432a925980cc1), b(0xbc38cdaf39004192)), (b(0x3f9c63d2ec14aaf2), b(0xbc3ce030a686bd86)),
    (b(0x3fa149e3e4005a8d), b(0xbc253482d1f9d7d7)), (b(0x3fa5715c4c03ceef), b(0xbc2bbf88ec501b56)),
    (b(0x3fa9a187b573de7c), b(0xbc4727626c86b3ab)), (b(0x3faccb73cdddb2cc), b(0xbc4e48fb0500efd4)),
    (b(0x3fb08598b59e3a07), b(0xbc5dd7009902bf32)), (b(0x3fb2207b5c78549e), b(0xbc5cc0fbce104eaa)),
    (b(0x3fb4485e03dbdfad), b(0x3c51ba349aadbc6e)), (b(0x3fb5e95a4d9791cb), b(0x3c5f38745c5c450a)),
    (b(0x3fb8197e2f40e3f0), b(0x3c3b9f2dffbeed43)), (b(0x3fb9c0c32d4d2548), b(0x3c4fb0be3ccc1532)),
    (b(0x3fbb6ac88dad5b1c), b(0xbc40057eed1ca59f)), (b(0x3fbd179788219364), b(0x3c49daf7df76ad2a)),
    (b(0x3fbec739830a1120), b(0xbc4a2bf991780d3f)), (b(0x3fc08598b59e3a07), b(0xbc6dd7009902bf32)),
    (b(0x3fc160c8024b27b1), b(0xbc62d56ff61c2bfb)), (b(0x3fc23d712a49c202), b(0xbc66e38161051d69)),
    (b(0x3fc31b994d3a4f85), b(0xbc5c4716bdfc0cc9)), (b(0x3fc3fb45a59928cc), b(0xbc6d87e6a354d056)),
    (b(0x3fc4dc7b897bc1c8), b(0xbc6927d47803c5f4)), (b(0x3fc5737cc9018cdd), b(0x3c64f4d710fec38e)),
    (b(0x3fc6574ebe8c133a), b(0xbc3d34f0f4621bed)), (b(0x3fc73cb9074fd14d), b(0xbc6521a000b4cf01)),
    (b(0x3fc823c16551a3c2), b(0xbc61232ce70be781)), (b(0x3fc90c6db9fcbcd9), b(0x3c6054473941ad99)),
    (b(0x3fc9a8778debaa38), b(0x3c6f47dfd871f87f)), (b(0x3fca93ed3c8ad9e3), b(0x3c6bcafa9de97203)),
    (b(0x3fcb811730b823d2), b(0x3c3a0ee735d9f0ec)), (b(0x3fcc2028ab17f9b4), b(0x3c6f11aa3853a5f1)),
    (b(0x3fcd1037f2655e7b), b(0x3c660629242471a2)), (b(0x3fcdb13db0d48940), b(0x3c5aa11d49f96cb9)),
    (b(0x3fcea4449f04aaf5), b(0xbc6d33919ab94074)), (b(0x3fcf474b134df229), b(0xbc527c77ded76aad)),
    (b(0x3fd01eae5626c691), b(0xbc418290bd2932e2)), (b(0x3fd07138604d5862), b(0x3c7cdb16ed4e9138)),
    (b(0x3fd0c42d676162e3), b(0x3c5162c79d5d11ee)), (b(0x3fd14167ef367783), b(0x3c1e0936abd4fa6e)),
    (b(0x3fd1956d3b9bc2fa), b(0x3c77b9d68d50a15d)), (b(0x3fd1e9e1678899f4), b(0x3c7512c3749a1e4e)),
    (b(0x3fd269621134db92), b(0x3c7e0efadd9db02b)), (b(0x3fd2bef07cdc9354), b(0xbc782dad7fd86088)),
    (b(0x3fd314f1e1d35ce4), b(0xbc73d69909e5c3dc)), (b(0x3fd36b6776be1117), b(0xbc5324f0e883858e)),
    (b(0x3fd3c25277333184), b(0xbc72ad27e50a8ec6)), (b(0x3fd44591e0539f49), b(0xbc72b125247b0fa5)),
    (b(0x3fd49da7f3bcc41f), b(0xbc69964a168ccaca)), (b(0x3fd4f637ebba9810), b(0xbc758cb3124b9245)),
    (b(0x3fd54f431b7be1a9), b(0xbc7aacfdbbdab914)), (b(0x3fd5a8cadbbedfa1), b(0xbc5e6c2bdfb3e037)),
    (b(0x3fd602d08af091ec), b(0xbc56e8920c09b73f)), (b(0xbfd5ff3070a793d4), b(0x3c6bc60efafc6f6e)),
    (b(0xbfd5a42ab0f4cfe2), b(0x3c78ebcb7dee9a3d)), (b(0xbfd548a2c3add263), b(0x3c6819cf7e308ddb)),
    (b(0xbfd4ec973260026a), b(0x3c742a87d977dc5e)), (b(0xbfd4a7373cecf997), b(0xbc7cb140cabb6bdb)),
    (b(0xbfd44a41b463c47c), b(0x3c7d70c8309edcfc)), (b(0xbfd3ecc460ef5f50), b(0x3c54313e09807aff)),
    (b(0xbfd38ebdb38ed321), b(0x3c73e8cc159afd10)), (b(0xbfd347dd9a987d55), b(0x3c64dd4c580919f8)),
    (b(0xbfd2e8e2bae11d31), b(0x3c78f4cdb95ebdf9)), (b(0xbfd2895a13de86a3), b(0xbc77ad24c13f040e)),
    (b(0xbfd241558bfd1404), b(0x3be9bae06a5c872d)), (b(0xbfd1e0d0c33716be), b(0xbc6e55361a93fe61)),
    (b(0xbfd1980d2dd4236f), b(0xbc79d3d1b0e4d147)), (b(0xbfd136870293a8b0), b(0xbc77b66298edd24a)),
    (b(0xbfd0ed005f657da4), b(0xbc7c56bd2abfe82a)), (b(0xbfd0a324e27390e3), b(0xbc77dcfde8061c03)),
    (b(0xbfd0402594b4d041), b(0x3c628ec217a5022d)), (b(0xbfcfeb0233e607cc), b(0xbc66e32d5e8c707f)),
    (b(0xbfcf550a564b7b37), b(0xbc2c5f6dfd018c37)), (b(0xbfce8c0252aa5a60), b(0x3c46e03a39bfc89b)),
    (b(0xbfcdf46c0c722d2f), b(0xbc605616f20722e7)), (b(0xbfcd5c216b4fbb91), b(0xbc66e443597e4d40)),
    (b(0xbfccc320c0176502), b(0xbc6039a653793a85)), (b(0xbfcc2968558c18c1), b(0x3c673dee38a3fb6b)),
    (b(0xbfcb8ef670420c3b), b(0x3c6999bd0ee3fe88)), (b(0xbfcaf3c94e80bff3), b(0x3c5398cff3641985)),
    (b(0xbfca57df28244dcd), b(0x3c4b9af132a24e39)), (b(0xbfc9bb362e7dfb83), b(0xbc6575e31f003e0c)),
    (b(0xbfc91dcc8c340bde), b(0xbc5aaf77bfd17182)), (b(0xbfc87fa06520c911), b(0x3c6bf7fdbfa08d9a)),
    (b(0xbfc7e0afd630c274), b(0x3c583e270efcc373)), (b(0xbfc740f8f54037a5), b(0x3c5b264062a84cdb)),
    (b(0xbfc6a079d0f7aad2), b(0x3c1eedcbac2a7f18)), (b(0xbfc5ff3070a793d4), b(0x3c5bc60efafc6f6e)),
    (b(0xbfc55d1ad4232d6f), b(0x3c5ac8966e060839)), (b(0xbfc4f099f4a230b2), b(0xbc2a0a02a1b24794)),
    (b(0xbfc44d2b6ccb7d1e), b(0xbc69f4f6543e1f88)), (b(0xbfc3a8eb2d31a376), b(0x3c3220a8abf098f4)),
    (b(0xbfc303d718e47fd3), b(0x3c06b9c7d96091fa)), (b(0xbfc29552f81ff523), b(0xbc6301771c407dbf)),
    (b(0xbfc1eed90e2dc2c3), b(0x3c64e47b44db8540)), (b(0xbfc14785846742ac), b(0xbc6a28813e3a7f07)),
    (b(0xbfc0d77e7cd08e59), b(0xbc69a5dc5e9030ac)), (b(0xbfc02ebb42bf3d4b), b(0x3c4f4b9c01cb92c6)),
    (b(0xbfbf7b79fec37ddf), b(0x3c487e897ed01783)), (b(0xbfbe27076e2af2e6), b(0x3c361578001e0162)),
    (b(0xbfbd4313d66cb35d), b(0xbc5790dd951d90fa)), (b(0xbfbbeba818146765), b(0x3c5e2db7c7d5a130)),
    (b(0xbfbb05b49bee43fe), b(0xbc5160c7c252f298)), (b(0xbfb9ab42462033ad), b(0x3c42099e1c184e8e)),
    (b(0xbfb8c345d6319b21), b(0x3c24a697ab3424a9)), (b(0xbfb765bf23a6be13), b(0xbc50ff28ef6a592f)),
    (b(0xbfb67bb0726ec0fc), b(0x3c5b692c214ddbec)), (b(0xbfb590cafdf01c28), b(0xbc53d5c8aaea76d2)),
    (b(0xbfb42edcbea646f0), b(0xbc4ddd4f935996c9)), (b(0xbfb341d7961bd1d1), b(0x3c5b599f227becbb)),
    (b(0xbfb253f62f0a1417), b(0x3c1c125963fc4cfd)), (b(0xbfb0ed839b5526fe), b(0xbc27256ea8988a68)),
    (b(0xbfaffae9119b9303), b(0xbc3ba13162a9c446)), (b(0xbfae19070c276016), b(0x3c419918a7a17dc1)),
    (b(0xbfac355dd0921f2d), b(0x3c39b2a03e3be3a7)), (b(0xbfa95c830ec8e3eb), b(0xbc4f5a0e80520bf2)),
    (b(0xbfa77458f632dcfc), b(0xbc418d3ca87b9296)), (b(0xbfa58a5bafc8e4d5), b(0x3c4ce55c2b4e2b72)),
    (b(0xbfa39e87b9febd60), b(0x3c45bfa937f551bb)), (b(0xbfa1b0d98923d980), b(0x3c3e9ae889bac481)),
    (b(0xbf9d91a66c543cc4), b(0x3c1d34e608cbdaab)), (b(0xbf99ace7551cc514), b(0xbc33409c1df8167f)),
    (b(0xbf95c45a51b8d389), b(0x3c3b10b6c3ec21b4)), (b(0xbf91d7f7eb9eebe7), b(0x3c2d41fe63d2dbf9)),
    (b(0xbf8bcf712c74384c), b(0x3c1f6842688f499a)), (b(0xbf83e7295d25a7d9), b(0x3beff29a11443a06)),
    (b(0xbf77ee11ebd82e94), b(0x3c161e96e2fc5d90)), (b(0x0000000000000000), b(0x0000000000000000)),
];
/// sin(i/32)
pub const SIN: [D; 27] = [
    (b(0x0000000000000000), b(0x0000000000000000)), (b(0x3f9ffeaaaeeee86f), b(0xbc3cd406fb224ae2)),
    (b(0x3faffaaaeeed4edb), b(0xbc42d16d32684b69)), (b(0x3fb7f701032550e4), b(0x3c3afc2d1800501a)),
    (b(0x3fbfeaaeee86ee36), b(0xbc4afcb2bcc6f03b)), (b(0x3fc3eb312c5d66cb), b(0x3c647d666b66cb91)),
    (b(0x3fc7dc102fbaf2b5), b(0x3c45ab50e23c97c3)), (b(0x3fcbc6f84edc6199), b(0x3c69c1a56a7b0cab)),
    (b(0x3fcfaaeed4f31577), b(0xbc615d88508e32b8)), (b(0x3fd1c37d64c6b876), b(0x3c746076fe0dcff4)),
    (b(0x3fd3ad129769d3d8), b(0x3c003d550487839a)), (b(0x3fd591bc9fa2f597), b(0x3c67c74bac3fe0cb)),
    (b(0x3fd7710255764214), b(0xbc66ead7314bb6ce)), (b(0x3fd94a6be9f546c5), b(0xbc769ce13e683f58)),
    (b(0x3fdb1d8305321617), b(0xbc7ae242cb99f519)), (b(0x3fdce9d2e3d4a51f), b(0xbc62fc8a12dae298)),
    (b(0x3fdeaee8744b05f0), b(0xbc5789b43c9b027d)), (b(0x3fe0362939c69955), b(0xbc82d8cd78397b01)),
    (b(0x3fe110d0c4b69c3b), b(0x3c8d918998809981)), (b(0x3fe1e7343236574c), b(0x3c722a3fa4f41d5a)),
    (b(0x3fe2b91dea88421e), b(0xbc8fa371db216ab0)), (b(0x3fe386597456282b), b(0xbc710fada93b07a8)),
    (b(0x3fe44eb381cf386b), b(0xbc83ed6c1e6a5505)), (b(0x3fe511f9fd7b351c), b(0xbc85c0e861c48831)),
    (b(0x3fe5cffc16bf8f0d), b(0x3c896cb370eb578a)), (b(0x3fe6888a4e134b2f), b(0xbc86b7d37644d5e6)),
    (b(0x3fe73b7680dea578), b(0xbc72248306dc12a2)),
];
/// cos(i/32)
pub const COS: [D; 27] = [
    (b(0x3ff0000000000000), b(0x0000000000000000)), (b(0x3feffc00155527d3), b(0xbc83b54492d89b5b)),
    (b(0x3feff0015549f4d3), b(0x3c8328387b99426f)), (b(0x3fefdc06bf7e6b9b), b(0x3c831902b535f8db)),
    (b(0x3fefc015527d5bd3), b(0x3c8b68f35094efb8)), (b(0x3fef9c340a7cc428), b(0x3c8c5b6b063b7462)),
    (b(0x3fef706bdf9ece1c), b(0xbc8698c80c36dcb4)), (b(0x3fef3cc7c3b3d16e), b(0xbc621a3ad28a3494)),
    (b(0x3fef01549f7deea1), b(0x3c8d3c1e99e5cafd)), (b(0x3feebe214f76efa8), b(0xbc802f9f12ba543e)),
    (b(0x3fee733ea0193d40), b(0xbc86428b3546ce13)), (b(0x3fee20bf49acd6c1), b(0xbc5660aec7ef636b)),
    (b(0x3fedc6b7eb995912), b(0x3c54b364776dcd35)), (b(0x3fed653f073e4040), b(0xbc876236434bec37)),
    (b(0x3fecfc6cfa52ad9f), b(0x3c88b5b5508f2a0d)), (b(0x3fec8c5bf8ce1a84), b(0x3c7ab3d1a1590123)),
    (b(0x3fec1528065b7d50), b(0xbc8892111312e828)), (b(0x3feb96eeef58840e), b(0x3c545a3cc78fade0)),
    (b(0x3feb11d04162a4c6), b(0x3c71dd561efbc0c2)), (b(0x3fea85ed4373e02d), b(0x3c69be06385ec792)),
    (b(0x3fe9f368ed912f85), b(0xbc81d200c5791606)), (b(0x3fe95a67e00cb1fd), b(0xbc80befda21f862d)),
    (b(0x3fe8bb105a5dc900), b(0x3c8863e03e9474c1)), (b(0x3fe8158a31916d5d), b(0xbc6de8b90b8228de)),
    (b(0x3fe769fec655211f), b(0xbc6827d5cf8c68c5)), (b(0x3fe6b898fa9efb5d), b(0x3c715ac786ccf4b2)),
    (b(0x3fe6018526f563df), b(0x3c846ca5e0e432d0)),
];
/// atan(i/32)
pub const ATAN: [D; 33] = [
    (b(0x0000000000000000), b(0x0000000000000000)), (b(0x3f9ffd55bba97625), b(0xbc35ec431444912c)),
    (b(0x3faff55bb72cfdea), b(0xbc3c934d86d23f1d)), (b(0x3fb7ee182602f10f), b(0xbc5cfb654c0c3d98)),
    (b(0x3fbfd5ba9aac2f6e), b(0xbc4cd37686760c17)), (b(0x3fc3d6eee8c6626c), b(0x3c661a3b0ce9281b)),
    (b(0x3fc7b97b4bce5b02), b(0x3c5347b0b4f881ca)), (b(0x3fcb90d7529260a2), b(0x3c217b10d2e0e5ab)),
    (b(0x3fcf5b75f92c80dd), b(0x3c68ab6e3cf7afbd)), (b(0x3fd18bf5a30bf178), b(0x3c630ca4748b1bf9)),
    (b(0x3fd362773707ebcc), b(0xbc6963a544b672d8)), (b(0x3fd530ad9951cd4a), b(0xbc62566480884082)),
    (b(0x3fd6f61941e4def1), b(0xbc7c63aae6f6e918)), (b(0x3fd8b24d394a1b25), b(0x3c7b6d0ba3748fa8)),
    (b(0x3fda64eec3cc23fd), b(0xbc724dec1b50b7ff)), (b(0x3fdc0db4c94ec9f0), b(0xbc7cc1ce70934c34)),
    (b(0x3fddac670561bb4f), b(0x3c7a2b7f222f65e2)), (b(0x3fdf40dd0b541418), b(0xbc6a3992dc382a23)),
    (b(0x3fe0657e94db30d0), b(0xbc7d5b495f6349e6)), (b(0x3fe1255d9bfbd2a9), b(0xbc52bdaee1c0ee35)),
    (b(0x3fe1e00babdefeb4), b(0xbc5928df287a668f)), (b(0x3fe2958e59308e31), b(0xbc709e73b0c6c087)),
    (b(0x3fe345f01cce37bb), b(0x3c81021137c71102)), (b(0x3fe3f13fb89e96f4), b(0x3c7ecf8b492644f0)),
    (b(0x3fe4978fa3269ee1), b(0x3c72419a87f2a458)), (b(0x3fe538f57b89061f), b(0xbc81bb74abda520c)),
    (b(0x3fe5d58987169b18), b(0x3c60028e4bc5e7ca)), (b(0x3fe66d663923e087), b(0xbc76ea6febe8bbba)),
    (b(0x3fe700a7c5784634), b(0xbc78c34d25aadef6)), (b(0x3fe78f6bbd5d315e), b(0x3c8406a089803740)),
    (b(0x3fe819d0b7158a4d), b(0xbc7bf76229d3b917)), (b(0x3fe89ff5ff57f1f8), b(0xbc855b9a5e177a1b)),
    (b(0x3fe921fb54442d18), b(0x3c81a62633145c07)),
];
