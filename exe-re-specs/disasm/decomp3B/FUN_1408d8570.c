
void FUN_1408d8570(undefined8 param_1,undefined8 param_2,longlong *param_3)

{
  longlong lVar1;
  
  lVar1 = *param_3;
  if (lVar1 == 0) {
    return;
  }
  if (lVar1 != 0) {
    if (DAT_1458aee70 == (longlong *)0x0) {
      FUN_141962220();
    }
    (**(code **)(*DAT_1458aee70 + 0x30))(DAT_1458aee70,lVar1);
  }
  return;
}


