/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.enums.Swc4jAstBigIntSign;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstOptChainExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBigInt;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstLit;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigInteger;
import java.util.ArrayList;
import java.util.List;

/**
 * The type Unary expression processor.
 */
public final class UnaryExpressionProcessor extends BaseAstProcessor<Swc4jAstUnaryExpr> {
    private static final String NUMBER_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils";
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";

    /**
     * Constructs a new UnaryExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public UnaryExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static BigInteger getSignedValue(Swc4jAstBigInt bigInt) {
        return bigInt.getSign() == Swc4jAstBigIntSign.Minus ? bigInt.getValue().negate() : bigInt.getValue();
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUnaryExpr unaryExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr arg = unaryExpr.getArg();
        switch (unaryExpr.getOp()) {
            case Bang -> ConditionUtils.generateBoolean(code,
                    ConditionUtils.generateJump(compiler, code, classWriter, arg, true, false));
            case Delete -> generateDelete(code, classWriter, unaryExpr);
            case Minus -> generateMinus(code, classWriter, unaryExpr, returnTypeInfo);
            case Plus -> generatePlus(code, classWriter, unaryExpr, returnTypeInfo);
            case Tilde -> generateTilde(code, classWriter, unaryExpr, returnTypeInfo);
            case TypeOf -> generateTypeOf(code, classWriter, arg);
            case Void -> {
                compiler.getExpressionProcessor().generateDiscarded(code, classWriter, arg);
                code.aconst_null();
            }
        }
    }

    private void generateDelete(CodeBuilder code, ClassWriter classWriter, Swc4jAstUnaryExpr unaryExpr)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        ISwc4jAstExpr arg = AstUtils.stripParentheses(unaryExpr.getArg());
        var chain = arg instanceof Swc4jAstOptChainExpr optional ? optional : null;
        if ((chain == null ? arg : chain.getBase()) instanceof Swc4jAstMemberExpr memberExpr && !(memberExpr.getProp() instanceof Swc4jAstPrivateName)
                && ValueLocation.getClassReference(compiler, memberExpr.getObj()) == null) {
            GenericTypeInfo.ElementType elementType =
                    compiler.getTypeResolver().inferElementType(memberExpr.getObj());
            String objType = elementType.type();
            ValueLocation.checkWritable(compiler, memberExpr);
            ISwc4jAstExpr keyExpr = memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName
                    ? computedPropName.getExpr() : null;
            String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr,
                        "Delete operator not supported on Java arrays - arrays have fixed size");
            }
            boolean isMap = objType != null
                    && ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_MAP);
            boolean isList = objType != null && keyExpr != null
                    && ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_LIST);
            String owner = TypeConversionUtils.isObjectDescriptor(objType)
                    ? TypeConversionUtils.descriptorToInternalName(objType) : null;
            boolean isIndexed = owner != null && (compiler.getMemberResolver().findIndexTypeInfo(owner) != null
                    || compiler.getMemberResolver().findProperty(owner, JavaTypeInfo.INDEX_PROPERTY) != null);
            if (elementType.isKind(GenericTypeInfo.Kind.INTERSECTION)
                    && elementType.genericTypeInfo().getElementTypes().stream().anyMatch(part -> part.isKind(GenericTypeInfo.Kind.RECORD))) {
                isIndexed = true;
                for (var part : elementType.genericTypeInfo().getElementTypes()) {
                    if (name != null && !part.isKind(GenericTypeInfo.Kind.RECORD)
                            && compiler.getTypeResolver().hasMember(part, name)) {
                        if (!compiler.getTypeResolver().getOptionalMembers(part).contains(name)) {
                            throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr, "Cannot delete required property " + name);
                        }
                        if (compiler.getObjectLiteralProcessor().isInstanceType(part.type())) {
                            throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr, "Cannot delete interface property " + name);
                        }
                    }
                }
            }
            if (isIndexed && name != null && compiler.getMemberResolver().findProperty(owner, name) != null
                    && !compiler.getTypeResolver().getOptionalMembers(elementType).contains(name)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr, "Cannot delete required property " + name);
            }
            if (isMap || isList || isIndexed || ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType)) {
                List<Integer> skipped = new ArrayList<>();
                if (chain == null) {
                    compiler.getExpressionProcessor().generateValue(code, classWriter, memberExpr.getObj(), objType);
                } else {
                    compiler.getOptionalChainExpressionProcessor().generateDeleteReceiver(code, classWriter, chain, memberExpr, skipped);
                }
                GenericTypeInfo genericTypeInfo = elementType.genericTypeInfo();
                if (keyExpr == null) {
                    code.ldc(cp.addString(name));
                } else {
                    ValueLocation.generateRecordKey(compiler, code, classWriter, keyExpr, !isMap || genericTypeInfo == null
                            ? null : genericTypeInfo.getMembers() != null
                            ? ConstantJavaType.LJAVA_LANG_STRING : genericTypeInfo.getKeyType());
                }
                if (isMap && (genericTypeInfo != null || keyExpr == null)
                        && (genericTypeInfo == null || !genericTypeInfo.isRecord()
                        || ConstantJavaType.LJAVA_LANG_STRING.equals(genericTypeInfo.getKeyType()))) {
                    code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP,
                            ConstantJavaMethod.METHOD_REMOVE,
                            ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
                    code.pop();
                    code.iconst(1);
                } else {
                    code.invokestatic(cp.addMethodRef(
                            OBJECT_API_UTILS, "deleteMember", "(Ljava/lang/Object;Ljava/lang/Object;)Z"));
                }
                if (!skipped.isEmpty()) {
                    var end = CodeGeneratorUtils.generateGoto(code);
                    CodeGeneratorUtils.patchBranches(code, skipped);
                    code.pop();
                    code.iconst(1);
                    CodeGeneratorUtils.patchBranches(code, end);
                }
                return;
            }
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr,
                "The members of " + AstUtils.getSourceText(compiler, arg instanceof Swc4jAstMemberExpr memberExpr
                        ? memberExpr.getObj() : arg) + " cannot be deleted. Only the entries of an object, a map or a list can");
    }

    private void generateMinus(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUnaryExpr unaryExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr arg = unaryExpr.getArg();
        if (arg instanceof Swc4jAstNumber number) {
            compiler.getNumberLiteralProcessor().generateNumber(code, classWriter, number, true, returnTypeInfo);
            return;
        }
        if (arg instanceof Swc4jAstBigInt bigInt) {
            compiler.getBigIntLiteralProcessor().generateValue(
                    code, classWriter, getSignedValue(bigInt).negate(), returnTypeInfo);
            return;
        }
        String argType = compiler.getTypeResolver().inferTypeFromExpr(arg);
        if (argType != null
                && ConstantJavaType.ABBR_BOOLEAN.equals(TypeConversionUtils.getPrimitiveType(argType))) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr,
                    "Unary minus (-) not supported on boolean types");
        }
        String type = generateOperand(code, classWriter, unaryExpr);
        switch (type) {
            case ConstantJavaType.ABBR_DOUBLE -> code.dneg();
            case ConstantJavaType.ABBR_FLOAT -> code.fneg();
            case ConstantJavaType.ABBR_LONG -> code.lneg();
            case ConstantJavaType.ABBR_INTEGER -> code.ineg();
            case ConstantJavaType.LJAVA_MATH_BIGINTEGER -> code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.JAVA_MATH_BIGINTEGER, ConstantJavaMethod.METHOD_NEGATE,
                    ConstantJavaDescriptor.__LJAVA_MATH_BIGINTEGER));
            default -> code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    NUMBER_API_UTILS, "negate", "(Ljava/lang/Object;)Ljava/lang/Object;"));
        }
    }

    /**
     * Generate the operand of an arithmetic operator.
     *
     * @return the type of the operand on the stack, which is the one of the result
     */
    private String generateOperand(CodeBuilder code, ClassWriter classWriter, Swc4jAstUnaryExpr unaryExpr)
            throws Swc4jByteCodeCompilerException {
        String type = getOperandType(compiler.getTypeResolver().inferTypeFromExpr(unaryExpr.getArg()));
        if (type == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr,
                    "Unary " + unaryExpr.getOp().getName() + " is not supported for type: "
                            + TypeConversionUtils.descriptorToTypeName(
                            compiler.getTypeResolver().inferTypeFromExpr(unaryExpr.getArg())));
        }
        ArithmeticUtils.convertOperand(compiler, code, classWriter, unaryExpr.getArg(),
                compiler.getExpressionProcessor().generateValue(code, classWriter, unaryExpr.getArg(), null), type);
        return type;
    }

    private void generatePlus(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUnaryExpr unaryExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (unaryExpr.getArg() instanceof Swc4jAstBigInt bigInt) {
            compiler.getBigIntLiteralProcessor().generate(code, classWriter, bigInt, returnTypeInfo);
            return;
        }
        if (unaryExpr.getArg() instanceof Swc4jAstNumber number) {
            compiler.getNumberLiteralProcessor().generate(code, classWriter, number, returnTypeInfo);
            return;
        }
        String argType = compiler.getTypeResolver().inferTypeFromExpr(unaryExpr.getArg());
        if (argType != null && ArithmeticUtils.isErased(compiler, argType)) {
            // The value is checked at runtime
            generateOperand(code, classWriter, unaryExpr);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    NUMBER_API_UTILS, "plus", "(Ljava/lang/Object;)Ljava/lang/Object;"));
            return;
        }
        if (ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(argType)) {
            generateOperand(code, classWriter, unaryExpr);
            return;
        }
        if (argType == null || !TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(argType))) {
            String message = "Unary plus (+) not supported for type: "
                    + (argType == null ? "null" : TypeConversionUtils.descriptorToTypeName(argType));
            if (argType != null
                    && ConstantJavaType.ABBR_BOOLEAN.equals(TypeConversionUtils.getPrimitiveType(argType))) {
                message = "Unary plus (+) not supported on boolean types";
            } else if (ConstantJavaType.LJAVA_LANG_STRING.equals(argType)) {
                message = "Unary plus (+) string-to-number conversion not supported. "
                        + "Use explicit parsing: Integer.parseInt() or Double.parseDouble()";
            }
            throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr, message);
        }
        generateOperand(code, classWriter, unaryExpr);
    }

    private void generateTilde(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUnaryExpr unaryExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        ISwc4jAstExpr arg = unaryExpr.getArg();
        if (arg instanceof Swc4jAstBigInt bigInt) {
            compiler.getBigIntLiteralProcessor().generateValue(
                    code, classWriter, getSignedValue(bigInt).not(), returnTypeInfo);
            return;
        }
        String argType = compiler.getTypeResolver().inferTypeFromExpr(arg);
        String type = getOperandType(argType);
        if (type == null || ConstantJavaType.ABBR_FLOAT.equals(type)
                || ConstantJavaType.ABBR_BOOLEAN.equals(TypeConversionUtils.getPrimitiveType(
                argType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : argType))) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), unaryExpr,
                    "Bitwise NOT (~) requires integer type, got: "
                            + (argType == null ? "null" : TypeConversionUtils.descriptorToTypeName(argType)));
        }
        generateOperand(code, classWriter, unaryExpr);
        if (ConstantJavaType.ABBR_DOUBLE.equals(type)) {
            ArithmeticUtils.convertToInt32(compiler, code, classWriter, unaryExpr, type);
            code.iconst(-1);
            code.ixor();
            code.i2d();
            return;
        }
        switch (type) {
            case ConstantJavaType.ABBR_LONG -> {
                code.ldc2_w(cp.addLong(-1L));
                code.lxor();
            }
            case ConstantJavaType.ABBR_INTEGER -> {
                code.iconst(-1);
                code.ixor();
            }
            case ConstantJavaType.LJAVA_MATH_BIGINTEGER -> code.invokevirtual(cp.addMethodRef(
                    ConstantJavaType.JAVA_MATH_BIGINTEGER, ConstantJavaMethod.METHOD_NOT,
                    ConstantJavaDescriptor.__LJAVA_MATH_BIGINTEGER));
            default -> code.invokestatic(cp.addMethodRef(
                    NUMBER_API_UTILS, ConstantJavaMethod.METHOD_NOT, "(Ljava/lang/Object;)Ljava/lang/Object;"));
        }
    }

    private void generateTypeOf(CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr arg)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String argType = compiler.getTypeResolver().inferTypeFromExpr(arg);
        // An object can be null, and an object with one method is no function
        String result = compiler.getTypeResolver().isUndefined(arg) ? ConstantJavaType.TYPEOF_UNDEFINED
                : argType != null && (arg instanceof ISwc4jAstLit || ConstantJavaType.ABBR_VOID.equals(argType)
                || TypeConversionUtils.isPrimitiveType(argType)) ? TypeConversionUtils.getTypeOfResult(argType) : null;
        if (result == null) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, arg, ConstantJavaType.LJAVA_LANG_OBJECT);
            code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "typeOf", "(Ljava/lang/Object;)Ljava/lang/String;"));
            return;
        }
        if (!(arg instanceof ISwc4jAstLit) && !(arg instanceof Swc4jAstIdent)) {
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, arg);
        }
        code.ldc(cp.addString(result));
    }

    private String getOperandType(String type) {
        String argType = ArithmeticUtils.getValueType(compiler, type);
        if (ArithmeticUtils.isErased(compiler, argType)) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        if (ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(argType)) {
            return argType;
        }
        return TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(argType))
                ? TypeResolver.getWidenedType(argType, argType) : null;
    }

    /**
     * Infer the type of a unary expression.
     *
     * @param unaryExpr the unary expression
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public String inferType(Swc4jAstUnaryExpr unaryExpr) throws Swc4jByteCodeCompilerException {
        return switch (unaryExpr.getOp()) {
            case Bang, Delete -> ConstantJavaType.ABBR_BOOLEAN;
            case TypeOf -> ConstantJavaType.LJAVA_LANG_STRING;
            case Void -> ConstantJavaType.LJAVA_LANG_OBJECT;
            default -> {
                if (unaryExpr.getOp() == Swc4jAstUnaryOp.Minus
                        && unaryExpr.getArg() instanceof Swc4jAstNumber number) {
                    yield compiler.getNumberLiteralProcessor().inferType(number, true);
                }
                String type = getOperandType(compiler.getTypeResolver().inferTypeFromExpr(unaryExpr.getArg()));
                yield type == null ? ConstantJavaType.LJAVA_LANG_OBJECT : type;
            }
        };
    }
}
