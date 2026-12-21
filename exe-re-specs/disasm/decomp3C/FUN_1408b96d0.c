
undefined8
FUN_1408b96d0(longlong *param_1,undefined8 param_2,undefined8 *param_3,undefined8 param_4)

{
  uint *puVar1;
  int iVar2;
  undefined8 uVar3;
  int iVar4;
  undefined4 uVar5;
  undefined8 *puVar6;
  uint uVar7;
  longlong *plVar8;
  undefined2 *puVar9;
  int iVar10;
  undefined8 *puVar11;
  
  if (*(int *)((longlong)param_1 + 0x34) == 0) {
    iVar10 = (int)param_1[1];
    *(int *)(param_1 + 1) = iVar10 + 1;
    if (*(int *)((longlong)param_1 + 0xc) < iVar10 + 1) {
      FUN_140821520(param_1,iVar10);
    }
    iVar4 = FUN_1407e3ed0(param_1 + 2,1);
    uVar7 = iVar4 >> 0x1f & 0x1f;
    iVar4 = iVar4 + uVar7;
    plVar8 = param_1 + 2;
    if ((longlong *)param_1[4] != (longlong *)0x0) {
      plVar8 = (longlong *)param_1[4];
    }
    puVar1 = (uint *)((longlong)plVar8 + (longlong)(iVar4 >> 5) * 4);
    *puVar1 = *puVar1 & ~(1 << (((byte)iVar4 & 0x1f) - (char)uVar7 & 0x1f));
  }
  else {
    iVar10 = (int)param_1[6];
    iVar4 = *(int *)((longlong)param_1 + 0x34) + -1;
    iVar2 = *(int *)(*param_1 + 4 + (longlong)iVar10 * 0x28);
    *(int *)(param_1 + 6) = iVar2;
    *(int *)((longlong)param_1 + 0x34) = iVar4;
    if (iVar4 != 0) {
      *(undefined4 *)(*param_1 + (longlong)iVar2 * 0x28) = 0xffffffff;
    }
  }
  plVar8 = param_1 + 2;
  if ((longlong *)param_1[4] != (longlong *)0x0) {
    plVar8 = (longlong *)param_1[4];
  }
  puVar1 = (uint *)((longlong)plVar8 + (longlong)((int)(iVar10 + (iVar10 >> 0x1f & 0x1fU)) >> 5) * 4
                   );
  *puVar1 = *puVar1 | 1 << ((byte)iVar10 & 0x1f);
  puVar6 = (undefined8 *)(*param_1 + (longlong)iVar10 * 0x28);
  puVar11 = (undefined8 *)0x0;
  if (puVar6 != (undefined8 *)0x0) {
    puVar11 = (undefined8 *)*param_3;
    uVar3 = param_3[1];
    *puVar6 = 0;
    *puVar6 = *puVar11;
    *puVar11 = 0;
    *(undefined4 *)(puVar6 + 1) = *(undefined4 *)(puVar11 + 1);
    *(undefined4 *)((longlong)puVar6 + 0xc) = *(undefined4 *)((longlong)puVar11 + 0xc);
    puVar11[1] = 0;
    FUN_1407e2ac0(puVar6 + 2,uVar3);
    *(undefined4 *)(puVar6 + 4) = 0xffffffff;
    puVar11 = puVar6;
  }
  iVar4 = *(int *)(puVar11 + 1);
  if (iVar4 == 0) {
    puVar9 = &DAT_1440413c0;
  }
  else {
    puVar9 = (undefined2 *)*puVar11;
  }
  puVar6 = (undefined8 *)(ulonglong)(iVar4 - 1);
  if (iVar4 == 0) {
    puVar6 = (undefined8 *)0x0;
  }
  uVar5 = FUN_1407e2500(puVar6,puVar9);
  FUN_1408ddfc0(param_1,param_2,uVar5,puVar11,iVar10,param_4);
  return param_2;
}


