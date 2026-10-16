
/* WARNING: Function: __alloca_probe replaced with injection: alloca_probe */
/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

undefined4 FUN_004b2670(int param_1,float param_2,undefined4 param_3,int param_4)

{
  int iVar1;
  int iVar2;
  bool bVar3;
  float fVar4;
  undefined1 uVar5;
  char cVar6;
  int iVar7;
  float *pfVar8;
  undefined4 uVar9;
  uint uVar10;
  float fVar11;
  int in_ECX;
  int iVar12;
  int iVar13;
  float unaff_EBX;
  float unaff_ESI;
  int *piVar14;
  undefined4 *puVar15;
  int **ppiVar16;
  undefined4 unaff_EDI;
  int iVar17;
  int *piVar18;
  undefined1 *puVar19;
  uint uVar20;
  undefined4 *puVar21;
  float10 fVar22;
  undefined4 uStack_168c;
  undefined4 uStack_1688;
  float fStack_1684;
  undefined4 *puStack_1680;
  undefined4 *puStack_167c;
  float fStack_1678;
  int *piStack_1674;
  float fStack_1634;
  int *local_1630;
  undefined4 uStack_162c;
  undefined4 local_1628;
  undefined4 uStack_1624;
  undefined4 uStack_1620;
  undefined1 *local_161c;
  float local_1618;
  undefined4 uStack_1614;
  undefined1 *local_1610;
  int *local_160c;
  int *local_1608;
  float local_1604;
  char local_15fd;
  undefined1 *local_15fc;
  undefined4 local_15f8;
  float fStack_15f4;
  undefined4 local_15f0;
  float fStack_15ec;
  float fStack_15e8;
  float fStack_15e4;
  float fStack_15e0;
  float fStack_15dc;
  float fStack_15d8;
  float fStack_15d4;
  undefined4 uStack_15cc;
  undefined4 uStack_15c8;
  undefined4 uStack_15c4;
  undefined4 uStack_15b8;
  undefined4 uStack_15b4;
  undefined4 uStack_15b0;
  undefined4 uStack_15ac;
  undefined1 auStack_15a4 [12];
  float fStack_1598;
  float fStack_1594;
  float fStack_1590;
  undefined4 uStack_158c;
  undefined4 uStack_1588;
  undefined1 *puStack_157c;
  int iStack_1578;
  int iStack_1574;
  int iStack_1570;
  float fStack_1568;
  int iStack_1564;
  char cStack_1560;
  undefined1 auStack_155c [8];
  int aiStack_1554 [22];
  undefined4 auStack_14fc [18];
  int *apiStack_14b4 [22];
  undefined4 uStack_145c;
  float fStack_1458;
  float fStack_1454;
  undefined4 uStack_1450;
  float fStack_1448;
  int iStack_1444;
  int iStack_1440;
  undefined1 auStack_143c [4];
  int iStack_1438;
  int iStack_1434;
  int iStack_1430;
  int iStack_1428;
  int iStack_1424;
  int iStack_1420;
  int iStack_1418;
  int iStack_1414;
  int iStack_1410;
  undefined1 auStack_13f8 [386];
  undefined1 uStack_1276;
  float fStack_1270;
  float fStack_126c;
  float fStack_1260;
  float fStack_125c;
  undefined4 uStack_1258;
  float fStack_1250;
  float fStack_124c;
  float fStack_1248;
  undefined4 uStack_1240;
  undefined4 uStack_123c;
  undefined4 uStack_1238;
  float fStack_1230;
  float fStack_122c;
  float fStack_1228;
  undefined1 auStack_1210 [386];
  undefined1 uStack_108e;
  int iStack_1088;
  int aiStack_1078 [4];
  float fStack_1068;
  int iStack_1064;
  char acStack_1060 [4];
  undefined1 auStack_105c [96];
  undefined4 auStack_ffc [18];
  undefined4 auStack_fb4 [219];
  int *piStack_c48;
  uint uStack_c34;
  int aiStack_c24 [760];
  int *piStack_44;
  undefined1 uStack_2c;
  undefined1 uStack_28;
  void *pvStack_24;
  void *pvStack_1c;
  undefined1 *puStack_18;
  undefined4 uStack_14;
  
  uStack_14 = 0xffffffff;
  puStack_18 = &LAB_00b359c9;
  pvStack_1c = ExceptionList;
  pvStack_24 = (void *)0x4b2696;
  ExceptionList = &pvStack_1c;
  FUN_0053aaa0();
  FUN_0053a4f0();
  local_161c = DAT_00d71264;
  FUN_007bdf30();
  if (*(char *)(in_ECX + 0xda8) != '\0') {
    FUN_007bd800();
    FUN_00797e40();
  }
  iVar7 = FUN_007bdea0();
  local_1630 = (int *)((float)iVar7 * param_2);
  local_1604 = param_2;
  local_15f8 = (float)iVar7;
  uVar5 = FUN_004af810();
  uStack_1620 = (float)CONCAT13(uVar5,(undefined3)uStack_1620);
  FUN_007bdd90();
  if ((*(int *)(DAT_00d64e18 + 8) == 3) ||
     (uStack_162c = uStack_162c & 0xffffff, *(int *)(DAT_00d64e18 + 8) == 2)) {
    uStack_162c = CONCAT13(1,(undefined3)uStack_162c);
  }
  cVar6 = FUN_007990b0();
  if (uStack_162c._3_1_ == '\0') {
LAB_004b2777:
    uStack_1614 = (float)((uint)uStack_1614 & 0xffffff);
  }
  else {
    uStack_1614 = (float)CONCAT13(1,(uint3)uStack_1614);
    if (cVar6 == '\0') goto LAB_004b2777;
  }
  if (uStack_162c._3_1_ == '\0') {
    local_15fd = '\0';
  }
  else {
    local_15fd = FUN_00870070();
  }
  iVar17 = *(int *)(*(int *)(in_ECX + 0x14) + 0xe4);
  uStack_1614._0_2_ = CONCAT11(*(int *)(iVar17 + 0x10) == 1,(undefined1)uStack_1614);
  cVar6 = FUN_004d8c30();
  if ((cVar6 == '\0') || (*(int *)(DAT_00d64e10 + 0x4c) < 0x32)) {
    uStack_1614._0_3_ = (uint3)(ushort)uStack_1614;
  }
  else {
    uStack_1614._0_3_ = CONCAT12(1,(ushort)uStack_1614);
    cVar6 = FUN_007990b0();
    if ((cVar6 == '\0') &&
       (((iVar17 = *(int *)(iVar17 + 0x10), iVar17 == 5 || (iVar17 == 6)) ||
        ((iVar17 == 9 && (*(char *)(DAT_00d64e40 + 8) == '\0')))))) {
      FUN_0079bbf0();
    }
  }
  if (((uStack_162c._3_1_ == '\0') || (local_15fd == '\0')) && (uStack_1614._1_1_ == '\0')) {
    FUN_004b06f0();
  }
  iVar17 = *(int *)(in_ECX + 0x14);
  local_1628 = *(float *)(iVar17 + 500);
  if (local_1628 != 0.0) {
    local_1618 = *(float *)(iVar17 + 0x178);
    local_15fc = *(undefined1 **)(iVar17 + 0x1fc);
    local_160c = *(int **)(iVar17 + 0x1f8);
    local_1610 = *(undefined1 **)(iVar17 + 0x14);
    local_1608 = *(int **)(iVar17 + 0x10c);
    FUN_004e0a50();
    iVar7 = (int)local_15f8;
  }
  if (((DAT_00d69418 != '\0') && (*(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0xe4) + 0x10) == 10))
     && (cVar6 = FUN_004d8c20(), cVar6 == '\0')) {
    *(undefined1 *)(in_ECX + 0x1a730) = 1;
    FUN_007af380();
  }
  if ((DAT_00d69948 != '\0') && (*(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0xe4) + 0x10) == 10)) {
    *(undefined1 *)(in_ECX + 0x1a730) = 1;
    FUN_007af380();
  }
  cVar6 = FUN_005cee80();
  if ((cVar6 != '\0') || (uStack_1614._3_1_ != '\0')) {
    if (*(int *)(DAT_00d66ad0 + 0x14) != 0) {
      *(undefined1 *)(in_ECX + 0x1a730) = 1;
      FUN_007af380();
    }
    if ((uStack_162c._3_1_ == '\0') && (*(char *)(DAT_00d66ad0 + 0x10) != '\0')) {
      *(undefined1 *)(DAT_00d66ad0 + 0xc9) = 1;
      FUN_004b0100();
      *(undefined1 *)(DAT_00d66ad0 + 0x10) = 0;
      FUN_004b0a70();
    }
  }
  if (DAT_00d71240 != '\0') {
    iVar17 = *(int *)(*(int *)(in_ECX + 0x14) + 0xbc);
    if (*(int *)(iVar17 + 0x20c) != 0) {
      *(undefined4 *)(*(int *)(iVar17 + 0x20c) + 700) = *(undefined4 *)(in_ECX + 0x37c);
    }
    (**(code **)(*(int *)(in_ECX + 0x330) + 0x14))();
  }
  if ((((*(int *)(in_ECX + 0x1a734) == 0) && (DAT_00d710f0 != 0)) &&
      (*(char *)(DAT_00d710f0 + 0x1746e) != '\0')) && (*(char *)(DAT_00d710f0 + 0x1746d) == '\0')) {
    *(undefined4 *)(in_ECX + 0x1a74c) = 0x40000000;
    *(undefined4 *)(in_ECX + 0x1a734) = 1;
  }
  else {
    if ((*(int *)(in_ECX + 0x1a734) != 1) ||
       (fVar11 = *(float *)(in_ECX + 0x1a74c) - local_1604, *(float *)(in_ECX + 0x1a74c) = fVar11,
       0.0 < fVar11)) goto LAB_004b2a72;
    *(undefined4 *)(in_ECX + 0x1a734) = 2;
  }
  FUN_005311c0();
LAB_004b2a72:
  FUN_004d0450();
  FUN_007afa00();
  if (uStack_1620._3_1_ == '\0') {
    local_1628 = (float)local_1630;
    (**(code **)(*(int *)(in_ECX + 0x340) + 0x10))();
    FUN_004cfe10();
    FUN_007bc2a0();
    FUN_007bbb10();
    FUN_007b2130();
    FUN_008c3e60();
    if ((*(char *)(DAT_00d67514 + 0xc) != '\0') &&
       (((iVar17 = **(int **)(*(int *)(in_ECX + 0x14) + 0x14), iVar17 != 6 && (iVar17 != 7)) ||
        (DAT_00d71a34 != '\0')))) {
      (**(code **)(*(int *)(in_ECX + 0xda4) + 0x10))();
      (**(code **)(*(int *)(in_ECX + 0xda4) + 0x14))();
    }
    if ((DAT_00d11388 == '\0') || (DAT_00d11390 == '\0')) {
      uStack_1624 = (int *)((uint)uStack_1624 & 0xffffff);
    }
    else {
      uStack_1624 = (int *)CONCAT13(1,(undefined3)uStack_1624);
      (**(code **)(*(int *)(in_ECX + 0x358) + 0x14))();
    }
    (**(code **)(*(int *)(in_ECX + 0x370) + 0x10))();
    if (*(int *)(*(int *)(in_ECX + 0x14) + 0x1a4) != 0) {
      FUN_007a69b0();
    }
    iVar17 = 0;
    uStack_15b8 = 6;
    uStack_15b4 = 1;
    uStack_15b0 = 0;
    uStack_15ac = 0;
    uStack_1620 = (float)DAT_00d646c8;
    FUN_0053a530();
    GThread::OnExit(DAT_00d65ffc);
    FUN_007aedb0();
    fStack_15f4 = (float)(in_ECX + 0x38c);
    local_15f8 = unaff_EBX;
    (**(code **)(*(int *)(in_ECX + 0x1a680) + 0x14))();
    FUN_007b0370();
    local_1618 = *(float *)(in_ECX + 0x1a740);
    piVar14 = uStack_1624;
    if (0 < iVar7) {
      do {
        if ((uStack_162c._3_1_ != '\0') || (iVar7 = (**(code **)(*piVar14 + 4))(), iVar7 == 3)) {
          if (*(char *)(in_ECX + 0xda8) == '\0') {
            FUN_007bd820();
            DAT_00d714c4 = DAT_00d714c4 + 1;
            if ((DAT_00d11398 <= DAT_00d714c4) || (DAT_00d711f8 == '\0')) {
              DAT_00d714c4 = 0;
              local_161c = local_1610;
              if (DAT_00d71200 != '\0') {
                local_161c = (undefined1 *)(DAT_00d113a0 * (float)local_1610);
              }
              cVar6 = FUN_0053d0d0();
              if (cVar6 != '\0') {
                FUN_007ad540();
              }
              FUN_008c3b00();
              local_1608 = *(int **)(*(int *)(in_ECX + 0x14) + 0xe4);
              iVar7 = FUN_007bd7c0();
              if (iVar7 == 1) {
                FUN_007ccdc0();
                FUN_007cca00();
                FUN_007cc170();
                FUN_007ca8b0();
                if (*(int *)(*(int *)(in_ECX + 0x14) + 0x208) != 0) {
                  FUN_007c9760();
                }
              }
              FUN_008c3de0();
              GThread::OnExit(*(GThread **)(*(int *)(in_ECX + 0x14) + 0xac));
              FUN_0053a390();
              GThread::OnExit(*(GThread **)(*(int *)(in_ECX + 0x14) + 0xac));
              FUN_008c3d60();
              FUN_008c3ce0();
              FUN_007be150();
              FUN_0053a2e0();
              FUN_007ad3b0();
              FUN_007abac0();
              FUN_007bbb50();
              FUN_008c4030();
              FUN_004bd520();
              iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0x2c);
              fStack_15ec = *(float *)(iVar7 + 0x440) + *(float *)(iVar7 + 0x470);
              fStack_15e8 = *(float *)(iVar7 + 0x474) + *(float *)(iVar7 + 0x444);
              fStack_15e4 = *(float *)(iVar7 + 0x478) + *(float *)(iVar7 + 0x448);
              FUN_0053a580();
              FUN_0053a010();
              FUN_007ad390();
              FUN_0053a2f0();
              FUN_008c4340();
              FUN_007be400();
              iVar7 = FUN_007bd7c0();
              if (iVar7 == 0) {
                FUN_004afcd0();
                FUN_007cd060();
                FUN_007cc810();
                FUN_007cc490();
                GThread::OnExit(*(GThread **)(*(int *)(in_ECX + 0x14) + 0x1bc));
                if (*(int *)(*(int *)(in_ECX + 0x14) + 0x208) != 0) {
                  FUN_007c9770();
                }
              }
              FUN_007ad990();
              local_1618 = (float)local_161c + local_1618;
              *(int *)(in_ECX + 0x1a748) = *(int *)(in_ECX + 0x1a748) + 1;
              piVar14 = uStack_1624;
            }
          }
          else {
            FUN_008c3ed0();
          }
        }
        local_15fc = local_1610;
        local_15f8 = (float)((uint)CONCAT21(local_15f8._2_2_,*(undefined1 *)(in_ECX + 0x1ac14)) << 8
                            );
        (**(code **)(*(int *)(in_ECX + 0x370) + 0x14))();
        iVar17 = iVar17 + 1;
      } while (iVar17 < (int)local_1604);
    }
    local_161c = (undefined1 *)FUN_007bdd90();
    piVar14 = DAT_00d6c258;
    local_1628 = *(float *)(*(int *)(in_ECX + 0x14) + 0x50);
    *(char *)((int)local_1628 + 0x88) = (char)DAT_00d6c258[0x14];
    local_1608 = (int *)((float)(int)local_161c * (float)local_1610);
    piVar14 = piVar14 + 0xc;
    piVar18 = (int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x50) + 0x8c);
    for (iVar7 = 8; iVar7 != 0; iVar7 = iVar7 + -1) {
      *piVar18 = *piVar14;
      piVar14 = piVar14 + 1;
      piVar18 = piVar18 + 1;
    }
    if (0 < (int)local_161c) {
      GThread::OnExit((GThread *)0x0);
      FUN_00555350();
      (**(code **)(**(int **)(*(int *)(in_ECX + 0x14) + 0x150) + 4))();
      (**(code **)(**(int **)(*(int *)(in_ECX + 0x14) + 0x15c) + 4))();
    }
    puVar19 = local_161c;
    if (*(int *)(*(int *)(in_ECX + 0x14) + 0x1c8) != 0) {
      FUN_005553b0();
    }
    FUN_007a7730();
    if ((*(int *)(*(int *)(in_ECX + 0x14) + 500) != 0) && (iVar7 = FUN_007bd7c0(), iVar7 == 0)) {
      FUN_004e0930();
      piVar14 = *(int **)(*(int *)(in_ECX + 0x14) + 0x50);
      iVar7 = *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x1f8) + 0x8554);
      if (0 < iVar7) {
        iVar17 = 0;
        piVar18 = piVar14;
        do {
          piVar18 = piVar18 + 1;
          if (*(char *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x1f8) + 0x24 + iVar17) != '\0') {
            iVar13 = *piVar18;
            *(undefined4 *)(iVar13 + 0x1860) = 0;
            *(undefined1 *)(iVar13 + 0x185c) = 1;
          }
          iVar17 = iVar17 + 0x58;
          iVar7 = iVar7 + -1;
        } while (iVar7 != 0);
      }
      piVar18 = *(int **)(*(int *)(*(int *)(in_ECX + 0x14) + 0x1f8) + 0x8558);
      if (0 < (int)piVar18) {
        iVar7 = 0;
        uStack_1624 = piVar18;
        do {
          iVar17 = *(int *)(*(int *)(in_ECX + 0x14) + 0x1f8);
          if (*(char *)(iVar17 + 0x4f9 + iVar7) != '\0') {
            iVar13 = *(int *)(iVar17 + 0x4fc + iVar7);
            iVar12 = 0;
            if (iVar13 != -1) {
              iVar12 = piVar14[iVar13 + 1];
            }
            iVar17 = piVar14[*(int *)(iVar17 + 0x4c8 + iVar7) + 1];
            *(int *)(iVar17 + 0x1860) = iVar12;
            *(undefined1 *)(iVar17 + 0x185c) = 1;
          }
          iVar7 = iVar7 + 0x570;
          uStack_1624 = (int *)((int)uStack_1624 + -1);
        } while (uStack_1624 != (int *)0x0);
      }
      local_1628 = *(float *)(*(int *)(in_ECX + 0x14) + 0x10c);
      fStack_1634 = *(float *)(*(int *)(in_ECX + 0x14) + 0xbc);
      FUN_004e0af0();
      puVar19 = local_161c;
    }
    FUN_008c34a0();
    if (0 < (int)puVar19) {
      FUN_004cc080();
      FUN_00a79690();
      FUN_007ca650();
      FUN_005437c0();
      local_1628 = *(float *)(*(int *)(in_ECX + 0x14) + 0x178);
      fStack_1634 = *(float *)(*(int *)(in_ECX + 0x14) + 0x174);
      FUN_008700f0();
      FUN_00544980();
      FUN_007b2e60();
      puVar19 = local_161c;
    }
    FUN_0078e490();
    FUN_004d0310();
    if (0 < (int)puVar19) {
      FUN_007cb590();
      (**(code **)(**(int **)(*(int *)(in_ECX + 0x14) + 0x158) + 4))();
      FUN_007cb650();
      (**(code **)(**(int **)(*(int *)(in_ECX + 0x14) + 0x160) + 4))();
      iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0x2c);
      fStack_1678 = *(float *)(iVar7 + 0x464);
      uStack_168c = *(undefined4 *)(iVar7 + 0x450);
      uStack_1688 = *(undefined4 *)(iVar7 + 0x454);
      fStack_1684 = *(float *)(iVar7 + 0x458);
      puStack_167c = *(undefined4 **)(iVar7 + 0x460);
      piStack_1674 = *(int **)(iVar7 + 0x468);
      uStack_158c = *(undefined4 *)(iVar7 + 0x470);
      uStack_1588 = *(undefined4 *)(iVar7 + 0x474);
      local_15fc = (undefined1 *)&uStack_168c;
      fStack_1598 = fStack_1678;
      fStack_1594 = (float)piStack_1674;
      FUN_005824a0(puVar19,*(undefined4 *)(*(int *)(in_ECX + 0x14) + 0x154),
                   *(undefined4 *)(iVar7 + 0x8ec));
    }
    FUN_0053c230();
    FUN_007aba00();
    FUN_007acc10();
    FUN_007acfd0();
    iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0x2c);
    uStack_145c = *(undefined4 *)(iVar7 + 0x440);
    fStack_1458 = *(float *)(iVar7 + 0x444);
    fStack_1454 = *(float *)(iVar7 + 0x448);
    FUN_007ae490();
    FUN_007a7de0();
    FUN_007a7850();
    FUN_0054abe0();
    if (DAT_00d38e18 == -NAN) {
      iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0x50);
      iVar17 = FUN_0078e490();
      iVar7 = *(int *)(iVar7 + 4 + iVar17 * 4);
    }
    else {
      uStack_1614 = (float)(*(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x98) - 1);
      local_1628 = DAT_00d38e18;
      fStack_1634 = 0.0;
      pfVar8 = (float *)&local_1628;
      if (DAT_00d38e18 == 0.0) {
        pfVar8 = &fStack_1634;
      }
      if ((uint)uStack_1614 <= (uint)*pfVar8) {
        pfVar8 = (float *)&uStack_1614;
      }
      iVar7 = *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x50) + 4 + (int)*pfVar8 * 4);
    }
    uStack_15cc = *(undefined4 *)(iVar7 + 0x175c);
    uStack_15c8 = *(undefined4 *)(iVar7 + 0x1760);
    uStack_15c4 = *(undefined4 *)(iVar7 + 0x1764);
    FUN_007abb20();
    if ((DAT_00d711e4 != 0) && (DAT_00d71258 != '\0')) {
      DAT_00d71258 = '\0';
      iVar7 = FUN_00794350();
      fVar22 = (float10)FUN_005765a0();
      fStack_1634 = (float)fVar22;
      fVar22 = (float10)FUN_005765a0();
      local_1628 = (float)fVar22;
      fVar22 = (float10)FUN_005765a0();
      fStack_15ec = (float)fVar22;
      fStack_15e8 = local_1628;
      fStack_15e4 = fStack_1634;
      local_15fc = (undefined1 *)(*(float *)(iVar7 + 0x40) * DAT_00d11438);
      local_15f8 = *(float *)(iVar7 + 0x44) * DAT_00d11438;
      fStack_15f4 = *(float *)(iVar7 + 0x48) * DAT_00d11438;
      fStack_15dc = *(float *)(iVar7 + 0x10) + *(float *)(iVar7 + 0x40) * 2.0;
      fStack_15d8 = *(float *)(iVar7 + 0x14) + *(float *)(iVar7 + 0x44) * 2.0;
      fStack_15d4 = *(float *)(iVar7 + 0x18) + *(float *)(iVar7 + 0x48) * 2.0;
      iVar7 = FUN_00576500();
      DAT_00d1137c = iVar7 + 1U & 0x3fffffff;
      FUN_0054bfd0();
    }
    FUN_007c0320();
    iVar7 = FUN_007bd7c0();
    if (iVar7 == 0) {
      FUN_004cffb0();
    }
    FUN_007aabb0();
    FUN_0050cd80();
    FUN_004cbf10();
    FUN_004cc010();
    iVar7 = FUN_007bd7c0();
    if (iVar7 == 0) {
      FUN_00446a30();
      FUN_004d00e0();
    }
    FUN_0078e490();
    FUN_004b9e80();
    FUN_004cfca0();
    FUN_004f1ef0();
    cVar6 = FUN_00870710();
    if ((cVar6 == '\0') || (cVar6 = FUN_00870760(), cVar6 != '\0')) {
      bVar3 = false;
    }
    else {
      bVar3 = true;
    }
    if ((((bVar3) && (*(int *)(*(int *)(in_ECX + 0x14) + 0x130) != 0)) &&
        (uStack_1620._2_1_ == '\0')) &&
       (((char)((uint)unaff_EBX >> 0x18) == '\0' || (*(char *)(in_ECX + 0x1a731) == '\0')))) {
      FUN_00ab8870();
      FUN_007be180();
    }
    local_1628 = unaff_ESI;
    (**(code **)(*(int *)(in_ECX + 0x364) + 0x14))();
    pvStack_24 = (void *)0x0;
    local_1608 = DAT_00d6c258;
    if (((DAT_00d6c258[1] == 6) && (*DAT_00d6c258 != 6)) &&
       (*(int *)(*(int *)(in_ECX + 0x14) + 0xbc) != 0)) {
      FUN_00518c70();
    }
    local_1608 = (undefined4 *)0x0;
    uStack_162c = unaff_EDI;
    (**(code **)(*(int *)(in_ECX + 0x340) + 0x14))();
    iVar7 = FUN_007bd7c0();
    local_1610 = (undefined1 *)CONCAT31(local_1610._1_3_,iVar7 == 1);
    if ((iVar7 != 1) && (iVar7 = 0, 0 < *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x98)))
    {
      uStack_1620 = 0.0;
      do {
        iVar17 = FUN_0078e270();
        if ((iVar17 != -1) || (cVar6 = FUN_00ab8b50(), cVar6 != '\0')) {
          iVar17 = *(int *)(in_ECX + 0x14);
          local_1630 = *(int **)(iVar17 + 0x30);
          puStack_167c = *(undefined4 **)(iVar17 + 0x14);
          local_161c = *(undefined1 **)(iVar17 + 0x17c);
          uStack_162c = *(undefined4 *)(iVar17 + 0x138);
          uStack_1624 = *(int **)(iVar17 + 0xe4);
          fStack_1678 = *(float *)(iVar17 + 0x50);
          local_1618 = *(float *)(iVar17 + 0x58);
          piStack_1674 = *(int **)((int)fStack_1678 + 4 + iVar7 * 4);
          puStack_1680 = *(undefined4 **)((int)local_1618 + 4 + iVar7 * 4);
          fStack_1684 = 6.90929e-39;
          FUN_004cf7a0();
          FUN_007b00a0();
          FUN_007aea10();
        }
        uStack_1620 = (float)((int)uStack_1620 + 0x10c);
        iVar7 = iVar7 + 1;
      } while (iVar7 < *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x98));
    }
    iVar7 = *(int *)(in_ECX + 0x14);
    local_1630 = *(int **)(iVar7 + 300);
    local_161c = *(undefined1 **)(iVar7 + 0xac);
    uStack_162c = *(undefined4 *)(iVar7 + 0x50);
    piStack_1674 = *(int **)(iVar7 + 0xe4);
    fStack_1678 = *(float *)(iVar7 + 0x14);
    puStack_167c = (undefined4 *)0x4b3d06;
    puStack_167c = (undefined4 *)FUN_007990b0();
    fStack_1684 = 6.909573e-39;
    puStack_1680 = &local_1628;
    FUN_004cd610();
    FUN_00794ce0();
    iVar7 = 0;
    uStack_28 = 1;
    local_1630 = DAT_00d6f96c;
    if (0 < *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x9c)) {
      piVar14 = DAT_00d6f96c + 0x21;
      do {
        iVar17 = FUN_0078e490();
        *piVar14 = iVar17;
        iVar7 = iVar7 + 1;
        piVar14 = piVar14 + 1;
      } while (iVar7 < *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x9c));
    }
    iVar7 = *(int *)(in_ECX + 0x14);
    local_161c = *(undefined1 **)(iVar7 + 0x14);
    uStack_162c = *(undefined4 *)(iVar7 + 0xe4);
    uStack_1620 = *(float *)(iVar7 + 0x78);
    piStack_1674 = *(int **)(iVar7 + 0x54);
    fStack_1678 = *(float *)(iVar7 + 0x50);
    local_1630 = (int *)0x0;
    puStack_1680 = (undefined4 *)0x4b3ded;
    puStack_167c = &local_1628;
    FUN_004cf720();
    FUN_007988d0();
    FUN_004e0260();
    iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0x170);
    uVar9 = FUN_00794200();
    *(undefined4 *)(iVar7 + 0x30) = uVar9;
    for (uVar20 = 0; uVar10 = FUN_00794200(), uVar20 < uVar10; uVar20 = uVar20 + 1) {
      iVar17 = *(int *)(iVar7 + 0x38);
      uVar9 = FUN_00794350();
      *(undefined4 *)(iVar17 + uVar20 * 4) = uVar9;
    }
    FUN_008b5390();
    iVar7 = *(int *)(in_ECX + 0x14);
    local_161c = *(undefined1 **)(iVar7 + 0xbc);
    if ((local_161c != (undefined1 *)0x0) && ((char)local_1610 == '\0')) {
      uStack_162c = *(undefined4 *)(iVar7 + 0x178);
      uStack_1620 = *(float *)(iVar7 + 0x174);
      piStack_1674 = *(int **)(iVar7 + 0x140);
      fStack_1678 = *(float *)(iVar7 + 0xe4);
      puStack_167c = *(undefined4 **)(iVar7 + 0x14);
      puStack_1680 = *(undefined4 **)(iVar7 + 0x130);
      fStack_1684 = *(float *)(iVar7 + 0x28);
      uStack_1688 = *(undefined4 *)(iVar7 + 0x50);
      uStack_168c = *(undefined4 *)(iVar7 + 0x54);
      uStack_1624 = piStack_1674;
      local_1618 = fStack_1678;
      local_1608 = puStack_167c;
      local_1604 = (float)puStack_1680;
      FUN_004bee50(&local_1628);
      (**(code **)(**(int **)(*(int *)(in_ECX + 0x14) + 0xbc) + 0x34))();
      FUN_004467e0();
      FUN_00786ea0();
      FUN_00785360();
    }
    uVar20 = 0;
    if (DAT_00d710f0 != 0) {
      piStack_44 = aiStack_c24;
      uStack_c34 = 0;
      puStack_157c = auStack_15a4;
      uStack_15b4 = 0;
      uStack_28 = 3;
      FUN_004bb440();
      FUN_00556580();
      uStack_15b4 = 0;
      uStack_28 = 1;
      if (uStack_c34 != 0) {
        piVar14 = aiStack_c24;
        do {
          (**(code **)(*piVar14 + 8))();
          uVar20 = uVar20 + 1;
          piVar14 = piVar14 + 0x13;
        } while (uVar20 < uStack_c34);
      }
    }
    FUN_00797120();
    if (*(int *)(*(int *)(in_ECX + 0x14) + 0x118) != 0) {
      iVar17 = 0;
      apiStack_14b4[0] = aiStack_1554;
      iStack_1564 = 0;
      iStack_1574 = *(undefined4 *)(in_ECX + 0x1a740);
      iVar7 = *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x98);
      iVar13 = 0;
      uStack_28 = 5;
      piVar14 = DAT_00d6f96c;
      if (0 < iVar7) {
        do {
          iVar2 = piVar14[1];
          iVar12 = *(int *)(iVar2 + 0x9c);
          iVar1 = *(int *)(iVar2 + 0xa0);
          iVar2 = *(int *)(iVar2 + 0xa4);
          iStack_1564 = iVar17 + 1;
          if (aiStack_1554 + iVar17 * 5 != (int *)0x0) {
            aiStack_1554[iVar17 * 5] = iVar13;
            aiStack_1554[iVar17 * 5 + 1] = iVar12;
            aiStack_1554[iVar17 * 5 + 2] = iVar1;
            aiStack_1554[iVar17 * 5 + 3] = iVar2;
          }
          iVar13 = iVar13 + 1;
          iVar17 = iStack_1564;
          piVar14 = piVar14 + 1;
        } while (iVar13 < iVar7);
      }
      if (*(int *)(*(int *)(in_ECX + 0x14) + 0x118) != 0) {
        FUN_00ab6cd0();
      }
      uStack_28 = 1;
    }
    iVar7 = FUN_004467f0();
    if ((iVar7 == 1) && (local_1628._3_1_ != '\0')) {
      FUN_0079a530();
    }
    FUN_004aa6b0();
    FUN_004b8dd0();
    fVar11 = DAT_00d66000;
    iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0xe4);
    fStack_1678 = *(float *)(iVar7 + 0x10);
    puStack_167c = *(undefined4 **)(iVar7 + 8);
    local_1604 = *(float *)(*(int *)(in_ECX + 0x14) + 0x78);
    local_160c = DAT_00d6c258;
    piStack_1674 = (int *)0x0;
    puStack_1680 = (undefined4 *)0x4b41e7;
    fVar22 = (float10)FUN_004aa6c0();
    puStack_1680 = (undefined4 *)(float)fVar22;
    fStack_1684 = fVar11;
    uStack_1688 = 0x4b41f9;
    FUN_007b1490();
    local_160c = (int *)0x0;
    FUN_004b0290();
    FUN_007b1d10();
    (**(code **)(*(int *)(in_ECX + 0x34c) + 0x14))();
    iVar7 = *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0xe4) + 0x10);
    if (((iVar7 == 3) || (iVar7 == 5)) || (iVar7 == 9)) {
      uVar5 = 1;
    }
    else {
      uVar5 = 0;
    }
    *(undefined1 *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x20) + 0x192) = uVar5;
    FUN_0088a3e0();
    FUN_004b1c20();
    FUN_004b17e0();
    piStack_c48 = aiStack_1078;
    iStack_1088 = 0;
    piVar14 = *(int **)(*(int *)(in_ECX + 0x14) + 0x30);
    uStack_2c = 6;
    local_1608 = piVar14;
    if (*piVar14 == 6) {
      _eh_vector_constructor_iterator_(auStack_155c,0x10,6,FUN_00a35180,GThread::OnExit);
      iStack_1578 = DAT_00d752a8;
      iStack_1574 = DAT_00d752ac;
      iStack_1570 = DAT_00d752b0;
      fStack_1568 = 0.0;
      iStack_1564 = 0;
      cStack_1560 = 0;
      uStack_2c = 7;
      iVar7 = FUN_00794350();
      iStack_1578 = *(int *)(iVar7 + 0x10);
      iStack_1574 = *(int *)(iVar7 + 0x14);
      iStack_1570 = *(int *)(iVar7 + 0x18);
      fStack_1568 = DAT_00d113e8;
      iStack_1564 = DAT_00d113f0;
      cStack_1560 = DAT_00d113d8;
      if (DAT_00d113d8 != '\0') {
        FUN_00794350();
        FUN_007c45d0();
      }
      iVar7 = iStack_1088;
      iVar13 = iStack_1088 * 0x10c;
      local_160c = aiStack_1078 + iStack_1088 * 0x43;
      uStack_2c = 8;
      iVar17 = iStack_1088 + 1;
      if (local_160c != (int *)0x0) {
        *local_160c = iStack_1578;
        aiStack_1078[iStack_1088 * 0x43 + 1] = iStack_1574;
        aiStack_1078[iStack_1088 * 0x43 + 2] = iStack_1570;
        (&fStack_1068)[iStack_1088 * 0x43] = fStack_1568;
        (&iStack_1064)[iStack_1088 * 0x43] = iStack_1564;
        acStack_1060[iVar13] = cStack_1560;
        piStack_1674 = (int *)0x4b4464;
        iStack_1088 = iStack_1088 + 1;
        _eh_vector_copy_constructor_iterator_
                  (auStack_105c + iVar13,auStack_155c,0x10,6,FUN_00460010,GThread::OnExit);
        puVar15 = auStack_14fc;
        puVar21 = auStack_ffc + iVar7 * 0x43;
        for (iVar17 = 0x12; iVar17 != 0; iVar17 = iVar17 + -1) {
          *puVar21 = *puVar15;
          puVar15 = puVar15 + 1;
          puVar21 = puVar21 + 1;
        }
        ppiVar16 = apiStack_14b4;
        puVar15 = auStack_fb4 + iVar7 * 0x43;
        for (iVar13 = 0x12; piVar14 = local_1608, iVar17 = iStack_1088, iVar13 != 0;
            iVar13 = iVar13 + -1) {
          *puVar15 = *ppiVar16;
          ppiVar16 = ppiVar16 + 1;
          puVar15 = puVar15 + 1;
        }
      }
      iStack_1088 = iVar17;
      iStack_1578 = piVar14[0xe];
      iStack_1574 = piVar14[0xf];
      iStack_1570 = piVar14[0x10];
      fStack_1568 = DAT_00d113f8;
      uStack_2c = 7;
      iStack_1564 = DAT_00d11400;
      cStack_1560 = DAT_00d113e0;
      if (DAT_00d113e0 != '\0') {
        FUN_0050b370();
        fStack_1448 = (float)piVar14[0xe];
        iStack_1444 = piVar14[0xf];
        iStack_1440 = piVar14[0x10];
        uStack_2c = 9;
        if (&iStack_1438 != piVar14 + 0x12) {
          iStack_1438 = piVar14[0x12];
          iStack_1434 = piVar14[0x13];
          iStack_1430 = piVar14[0x14];
          iStack_1428 = piVar14[0x16];
          iStack_1424 = piVar14[0x17];
          iStack_1420 = piVar14[0x18];
          iStack_1418 = piVar14[0x1a];
          iStack_1414 = piVar14[0x1b];
          iStack_1410 = piVar14[0x1c];
        }
        uStack_1276 = 1;
        FUN_0050aac0();
        fStack_1458 = fStack_1454 * 1.7777778;
        uStack_1276 = 1;
        FUN_007c45d0();
        uStack_2c = 7;
        _eh_vector_destructor_iterator_(auStack_13f8,0x10,6,GThread::OnExit);
      }
      iVar17 = iStack_1088;
      iVar13 = iStack_1088 * 0x10c;
      local_160c = aiStack_1078 + iStack_1088 * 0x43;
      uStack_2c = 10;
      local_1608 = local_160c;
      iVar7 = iStack_1088 + 1;
      if (local_160c != (int *)0x0) {
        *local_160c = iStack_1578;
        aiStack_1078[iStack_1088 * 0x43 + 1] = iStack_1574;
        aiStack_1078[iStack_1088 * 0x43 + 2] = iStack_1570;
        (&fStack_1068)[iStack_1088 * 0x43] = fStack_1568;
        (&iStack_1064)[iStack_1088 * 0x43] = iStack_1564;
        acStack_1060[iVar13] = cStack_1560;
        piStack_1674 = (int *)0x4b46db;
        iStack_1088 = iStack_1088 + 1;
        _eh_vector_copy_constructor_iterator_
                  (auStack_105c + iVar13,auStack_155c,0x10,6,FUN_00460010,GThread::OnExit);
        puVar15 = auStack_14fc;
        puVar21 = auStack_ffc + iVar17 * 0x43;
        for (iVar7 = 0x12; iVar7 != 0; iVar7 = iVar7 + -1) {
          *puVar21 = *puVar15;
          puVar15 = puVar15 + 1;
          puVar21 = puVar21 + 1;
        }
        ppiVar16 = apiStack_14b4;
        puVar15 = auStack_fb4 + iVar17 * 0x43;
        for (iVar13 = 0x12; iVar7 = iStack_1088, iVar13 != 0; iVar13 = iVar13 + -1) {
          *puVar15 = *ppiVar16;
          ppiVar16 = ppiVar16 + 1;
          puVar15 = puVar15 + 1;
        }
      }
    }
    else {
      _eh_vector_constructor_iterator_(auStack_155c,0x10,6,FUN_00a35180,GThread::OnExit);
      fVar4 = _DAT_00d11410;
      iStack_1578 = DAT_00d752a8;
      iStack_1574 = DAT_00d752ac;
      iStack_1570 = DAT_00d752b0;
      fStack_1568 = 0.0;
      iStack_1564 = 0;
      cStack_1560 = 0;
      local_1608 = _DAT_00d11408;
      uStack_2c = 0xb;
      local_160c = (int *)FUN_00794200();
      fVar11 = (float)(int)local_160c;
      if ((int)local_160c < 0) {
        fVar11 = fVar11 + 4.2949673e+09;
      }
      fStack_1568 = fVar11 * fVar4 + (float)local_1608;
      if (((DAT_00d71248 == '\0') && (uVar20 = FUN_00794200(), uVar20 < 2)) &&
         ((iVar7 = *(int *)(*(int *)(in_ECX + 0x14) + 0xe4), *(int *)(iVar7 + 0x10) == 6 ||
          (*(int *)(iVar7 + 0x10) == 5)))) {
        cStack_1560 = '\0';
      }
      else {
        cStack_1560 = '\x01';
      }
      for (piVar14 = (int *)0x0; local_1630 = piVar14, fVar11 = (float)FUN_00794200(),
          piVar14 < (uint)fVar11; piVar14 = (int *)((int)piVar14 + 1)) {
        iVar7 = FUN_00794350();
        iStack_1578 = *(int *)(iVar7 + 0x10);
        iStack_1574 = *(int *)(iVar7 + 0x14);
        iStack_1570 = *(int *)(iVar7 + 0x18);
        if (cStack_1560 != '\0') {
          FUN_00794350();
          FUN_007c45d0();
        }
        iVar7 = iStack_1088;
        iVar13 = iStack_1088 * 0x10c;
        local_160c = aiStack_1078 + iStack_1088 * 0x43;
        uStack_2c = 0xc;
        local_1608 = local_160c;
        iVar17 = iStack_1088 + 1;
        if (local_160c != (int *)0x0) {
          *local_160c = iStack_1578;
          aiStack_1078[iStack_1088 * 0x43 + 1] = iStack_1574;
          aiStack_1078[iStack_1088 * 0x43 + 2] = iStack_1570;
          (&fStack_1068)[iStack_1088 * 0x43] = fStack_1568;
          (&iStack_1064)[iStack_1088 * 0x43] = iStack_1564;
          acStack_1060[iVar13] = cStack_1560;
          piStack_1674 = (int *)0x4b491b;
          iStack_1088 = iStack_1088 + 1;
          _eh_vector_copy_constructor_iterator_
                    (auStack_105c + iVar13,auStack_155c,0x10,6,FUN_00460010,GThread::OnExit);
          puVar15 = auStack_14fc;
          puVar21 = auStack_ffc + iVar7 * 0x43;
          for (iVar17 = 0x12; iVar17 != 0; iVar17 = iVar17 + -1) {
            *puVar21 = *puVar15;
            puVar15 = puVar15 + 1;
            puVar21 = puVar21 + 1;
          }
          ppiVar16 = apiStack_14b4;
          puVar15 = auStack_fb4 + iVar7 * 0x43;
          for (iVar13 = 0x12; piVar14 = local_1630, iVar17 = iStack_1088, iVar13 != 0;
              iVar13 = iVar13 + -1) {
            *puVar15 = *ppiVar16;
            ppiVar16 = ppiVar16 + 1;
            puVar15 = puVar15 + 1;
          }
        }
        iStack_1088 = iVar17;
        uStack_2c = 0xb;
      }
      iVar17 = 0;
      iVar7 = iStack_1088;
      if (0 < *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x9c)) {
        do {
          local_160c = (int *)FUN_0078e490();
          iVar7 = FUN_004467e0();
          if (*(int *)(*(int *)(iVar7 + 4 + DAT_00d02bb4 * 4) + 4) == 2) {
            local_1608 = *(int **)(iVar7 + 4 + DAT_00d03490 * 4);
            iVar7 = *(int *)(in_ECX + 0x14);
            iVar13 = *(int *)(*(int *)(*(int *)(*(int *)(iVar7 + 0xe4) + 0x1c) + iVar17 * 4) + 0x80
                             + DAT_00d02ccc * 4);
            uStack_168c = *(undefined4 *)(iVar13 + 4);
            fStack_1678 = *(float *)(iVar7 + 0x10c);
            puStack_167c = *(undefined4 **)(iVar7 + 0xac);
            piStack_1674 = (int *)local_1608[0xf];
            uStack_1688 = *(undefined4 *)(iVar13 + 8);
            fStack_1684 = *(float *)(iVar13 + 0xc);
            FUN_0044b8c0(local_160c,*(undefined4 *)(*(int *)(*(int *)(in_ECX + 0x14) + 0xe4) + 0x58)
                        );
            _eh_vector_constructor_iterator_(auStack_143c,0x10,6,FUN_00a35180,GThread::OnExit);
            fStack_1458 = local_15f8;
            fStack_1454 = fStack_15f4;
            uStack_1450 = local_15f0;
            fStack_1448 = DAT_00d113e8;
            uStack_2c = 0xd;
            iStack_1444 = DAT_00d113f0;
            iStack_1440 = CONCAT31(iStack_1440._1_3_,DAT_00d113d8);
            if (DAT_00d113d8 != '\0') {
              fStack_1594 = fStack_15e4;
              fVar11 = fStack_15e0 - fStack_15e4 * 0.0;
              fStack_1590 = fStack_15e0;
              uStack_1620 = fStack_15e8 * 0.0 - fStack_15e0 * 0.0;
              local_1630 = (int *)(fStack_15e4 * 0.0 - fStack_15e8);
              fStack_1598 = fStack_15e8;
              FUN_0050b370();
              fStack_1260 = local_15f8;
              fStack_125c = fStack_15f4;
              uStack_1258 = local_15f0;
              fStack_124c = uStack_1620;
              fStack_1248 = (float)local_1630;
              uStack_1240 = 0;
              uStack_1238 = 0;
              fStack_1230 = fStack_1598;
              fStack_122c = fStack_1594;
              uStack_2c = 0xe;
              uStack_123c = 0x3f800000;
              fStack_1228 = fStack_1590;
              uStack_108e = 1;
              fStack_1250 = fVar11;
              FUN_0050aac0();
              fStack_1270 = fStack_126c * 1.7777778;
              uStack_108e = 1;
              FUN_007c45d0();
              uStack_2c = 0xd;
              _eh_vector_destructor_iterator_(auStack_1210,0x10,6,GThread::OnExit);
            }
            FUN_004b10c0();
            uStack_2c = 0xb;
            _eh_vector_destructor_iterator_(auStack_143c,0x10,6,GThread::OnExit);
          }
          iVar17 = iVar17 + 1;
          iVar7 = iStack_1088;
        } while (iVar17 < *(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0x14) + 0x9c));
      }
    }
    iStack_1088 = iVar7;
    uStack_2c = 6;
    _eh_vector_destructor_iterator_(auStack_155c,0x10,6,GThread::OnExit);
    FUN_0078b980();
    FUN_0056a680();
    iVar7 = *(int *)(in_ECX + 0x14);
    uStack_1624 = (int *)((float)(param_4 / param_1) * (float)&fStack_15f4);
    if (*(int *)(*(int *)(iVar7 + 0x14) + 0x338) == 0) {
      local_1608 = *(int **)(iVar7 + 0x30);
      piStack_1674 = *(int **)(iVar7 + 0x178);
      fStack_1678 = *(float *)(iVar7 + 0x5c);
      puStack_167c = *(undefined4 **)(iVar7 + 0x50);
      puStack_1680 = *(undefined4 **)(iVar7 + 0xe4);
      uStack_1688 = 0x4b4d93;
      fStack_1684 = (float)uStack_1624;
      uStack_1620 = (float)puStack_1680;
      local_160c = piStack_1674;
      FUN_004c83e0();
    }
    FUN_00799090();
    iVar7 = FUN_007bd7c0();
    if (iVar7 == 0) {
      FUN_0079bde0();
    }
    FUN_004bf180();
    FUN_007af390();
    if (DAT_00d71240 != '\0') {
      (**(code **)(*(int *)(in_ECX + 0x330) + 0x18))();
    }
    (**(code **)(*(int *)(in_ECX + 0x340) + 0x18))();
    FUN_008b3f60();
    FUN_008c3cb0();
    iVar7 = *(int *)(in_ECX + 0x14);
    if (*(int *)(iVar7 + 500) != 0) {
      uStack_162c = *(undefined4 *)(iVar7 + 0x14);
      local_15f8 = *(float *)(iVar7 + 0x10c);
      FUN_004e0af0();
    }
    if ((*(char *)(in_ECX + 0x1a730) != '\0') && (cVar6 = FUN_007af3f0(), cVar6 == '\0')) {
      pvStack_1c = (void *)CONCAT31(pvStack_1c._1_3_,1);
      FUN_004b02e0();
      ExceptionList = pvStack_24;
      return 1;
    }
    if ((*(int *)(*(int *)(*(int *)(in_ECX + 0x14) + 0xe4) + 0x10) == 7) &&
       (cVar6 = FUN_007990b0(), cVar6 != '\0')) {
      *(undefined1 *)(in_ECX + 0x1ac1d) = 1;
    }
    if (*(char *)(in_ECX + 0x1ac1d) != '\0') {
      FUN_0079a5b0();
    }
    pvStack_1c = (void *)CONCAT31(pvStack_1c._1_3_,1);
    FUN_004b02e0();
  }
  else {
    FUN_004cbf10();
    FUN_004cfe10();
    FUN_004cffb0();
    (**(code **)(*(int *)(in_ECX + 0x370) + 0x10))();
    fStack_15f4 = (float)local_1608;
    local_15f0 = (uint)CONCAT21(local_15f0._2_2_,*(undefined1 *)(in_ECX + 0x1ac14)) << 8;
    (**(code **)(*(int *)(in_ECX + 0x370) + 0x14))();
    FUN_00446a30();
    iVar7 = *(int *)(in_ECX + 0x14);
    if (*(int *)(iVar7 + 0xbc) != 0) {
      piStack_1674 = *(int **)(iVar7 + 0x130);
      fStack_1678 = *(float *)(iVar7 + 0x28);
      puStack_167c = *(undefined4 **)(iVar7 + 0x50);
      puStack_1680 = *(undefined4 **)(iVar7 + 0x54);
      fStack_1684 = 0.0;
      uStack_1688 = 0x4b2b91;
      FUN_004bee50();
      (**(code **)(**(int **)(*(int *)(in_ECX + 0x14) + 0xbc) + 0x34))();
    }
    if (*(int *)(*(int *)(in_ECX + 0x14) + 500) != 0) {
      FUN_004e0930();
      FUN_004e0af0();
    }
    FUN_004aa6b0();
    FUN_004b8dd0();
  }
  ExceptionList = pvStack_24;
  return 0;
}

